# 啟動 ngrok，把固定網域轉到本機後端 127.0.0.1:8080
param([string]$Settings = 'D:\KitchenData\settings.ps1')
$ErrorActionPreference = 'Stop'
. $Settings

$config = Join-Path $DataDir 'ngrok.yml'   # 由 install-tasks.ps1 寫入 authtoken
& $NgrokExe http "--url=$NgrokDomain" --config $config --log stdout --log-level warn 127.0.0.1:8080 *>> (Join-Path $DataDir "logs\ngrok-$(Get-Date -Format yyyyMM).log")
exit $LASTEXITCODE
