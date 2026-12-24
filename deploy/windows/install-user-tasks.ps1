# 建立目前使用者的排程工作（不需系統管理員）：登入時啟動後端、每天 03:00 備份。
#   powershell -ExecutionPolicy Bypass -File deploy\windows\install-user-tasks.ps1
# 移除：Unregister-ScheduledTask -TaskName KitchenBackendUser,KitchenBackupUser -Confirm:$false
$ErrorActionPreference = 'Stop'
$me = [Security.Principal.WindowsIdentity]::GetCurrent().Name
$principal = New-ScheduledTaskPrincipal -UserId $me -LogonType Interactive

function New-PsAction($script) {
    New-ScheduledTaskAction -Execute 'powershell.exe' -Argument "-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File `"$(Join-Path $PSScriptRoot $script)`""
}

$server = New-ScheduledTaskSettingsSet -ExecutionTimeLimit ([TimeSpan]::Zero) -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries
$daily  = New-ScheduledTaskSettingsSet -StartWhenAvailable -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries

Register-ScheduledTask -TaskName KitchenBackendUser -Action (New-PsAction 'start-backend-user.ps1') -Trigger (New-ScheduledTaskTrigger -AtLogOn -User $me) -Principal $principal -Settings $server -Force | Out-Null
Register-ScheduledTask -TaskName KitchenBackupUser -Action (New-PsAction 'backup-user.ps1') -Trigger (New-ScheduledTaskTrigger -Daily -At 3am) -Principal $principal -Settings $daily -Force | Out-Null
Get-ScheduledTask KitchenBackendUser, KitchenBackupUser | Select-Object TaskName, State
