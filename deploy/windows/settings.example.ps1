# 複製到資料資料夾並改名為 settings.ps1，例如 D:\KitchenData\settings.ps1。
# 這個檔案含密鑰，不要放進版本控制，也不要傳給別人。

# 資料資料夾：database.ini（MySQL 連線）、備份、ngrok 設定都放這裡
$DataDir   = 'D:\KitchenData'

# Access Token 簽章金鑰：至少 32 字元的隨機字串（install-tasks.ps1 會自動產生並寫回）
$JwtSecret = ''

# 前端網址（Cloudflare Pages 正式網址），例如 https://kitchen-xxx.pages.dev
$CorsOrigin = ''

# ngrok 免費固定網域（ngrok 後台 → Domains 領取），例如 xxx.ngrok-free.app
$NgrokDomain = ''

# 程式位置
$BackendExe = 'D:\Project\Kitchen\backend\target\release\kitchen-backend.exe'
$NgrokExe   = 'C:\Users\user\AppData\Local\Programs\ngrok\ngrok.exe'   # 用絕對路徑：排程以 SYSTEM 執行

