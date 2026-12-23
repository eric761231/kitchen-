# 飽胃站（辦公室廚房管理系統）

自製 PWA（Flutter 網頁版）＋ Rust 後端 ＋ n8n ＋ SQLite，架在這台 Windows 電腦上。計畫與進度見 [PLAN.md](PLAN.md)。

## 目錄

| 路徑 | 內容 |
|---|---|
| `backend/` | Rust 後端（axum + sqlx + SQLite）。資料庫遷移在 `backend/migrations/`，整合測試在 `backend/tests/` |
| `app/` | Flutter App，主要以網頁版（PWA）發布 |
| `deploy/` | Caddy 設定、環境變數範本、Docker Compose（備用） |
| `legacy-line/` | 舊版 LINE Bot 計畫 |
| `Code.gs`、`appsscript.json` | 舊版 Apps Script 程式，保留供耗材流程邏輯參考 |

## 本機開發

後端使用 SQLite，不需另外安裝資料庫。資料檔預設在 `backend/data/kitchen.db`（可用 `DATABASE_PATH` 改位置），第一次啟動時自動建立。

```sh
cd backend
set JWT_SECRET=至少32字元的隨機字串
cargo run                                   # 啟動伺服器（預設 127.0.0.1:8081，自動套用資料庫遷移）
cargo run -- create-user boss 老闆 admin 密碼12345 A001  # 建立帳號（員工編號可省略）；忘記密碼：set-password <帳號> <新密碼>
cargo test                                  # 單元測試＋整合測試（暫存 SQLite，不影響正式資料）
```

App：

```sh
cd app
flutter run -d chrome --dart-define=API_BASE=http://localhost:8081
flutter build web                           # 輸出到 app/build/web，由 Caddy 提供
```

本機開發時 App 和後端不同源，後端要設 `CORS_ORIGIN`（例如 `http://localhost:5000`），並用 `flutter run -d chrome --web-port 5000 ...` 固定埠號。正式環境由 Caddy 同源提供，不要設定 CORS_ORIGIN。

### 用手機測試（搭配已開著的 ngrok）

ngrok 已轉到 `localhost:8081` 時，後端可以同時提供 App 網頁，不必先部署 Cloudflare Pages：

```sh
cd backend && cargo build --release
cd ../app  && flutter build web            # 不帶 API_BASE，與後端同源
powershell -ExecutionPolicy Bypass -File deploy\windows\run-local.ps1 -CreateUser amy,小美,admin,密碼12345   # 建帳號（含初始密碼）
powershell -ExecutionPolicy Bypass -File deploy\windows\run-local.ps1                              # 啟動，並顯示手機要開的網址
```

ngrok 免費方案第一次開網址會出現英文警告頁，按「Visit Site」即可。

要讓本機的 n8n 等工具呼叫內部 API（`/internal/*`），啟動前設定 `INTERNAL_KEY`（至少 16 字元）；呼叫時帶 `X-Internal-Key` 標頭。沒設定就整組停用，經 ngrok 進來的請求一律拒絕。

### 冰箱登記的標籤辨識

後端用 [Tesseract](https://github.com/UB-Mannheim/tesseract/wiki) 辨識標籤上的到期日。安裝時勾選「Chinese (Traditional)」語言包即可辨識中文；沒安裝時冰箱登記照常可用，只是到期日要手動輸入。後端依序尋找環境變數 `TESSERACT_PATH`、`PATH`、`C:\Program Files\Tesseract-OCR`，啟動記錄會顯示有沒有找到。

到期提醒每天 `REMINDER_HOUR` 點（預設 9，本機時間）以後發送，可用環境變數調整。

### 開發注意

- 需要 Flutter 3.44 以上。
- 專案路徑含中文時，`flutter analyze` 會當掉（Dart 分析伺服器的問題）。先建立英文路徑的目錄連結，再從那裡執行：`New-Item -ItemType Junction -Path C:\dev\kitchen -Target <專案路徑>`。
- `backend/migrations/` 已套用過的檔案不要再修改，要改結構就新增一個檔案。

## 部署（這台 Windows 電腦）

架構：前端放 **Cloudflare Pages**（免費 `xxx.pages.dev` 網址）；後端在這台電腦，經 **ngrok 免費固定網域**對外。兩者不同網址，後端以 `CORS_ORIGIN` 允許前端網址；App 每個請求帶 `ngrok-skip-browser-warning` 標頭，避開 ngrok 免費方案的瀏覽器警告頁。

### 你需要先準備（帳號都免費）

1. **ngrok**：註冊後在後台取得 Authtoken，並在 Domains 領取一個免費固定網域（例如 `xxx.ngrok-free.app`）。ngrok 程式已放在 `%LOCALAPPDATA%\Programs\ngrok\`。
2. **Cloudflare**：註冊帳號，用於 Pages。

### 安裝步驟

1. 前端編譯，指向後端網址：`cd app`，`flutter build web --dart-define=API_BASE=https://<ngrok 網域>`
2. 上傳到 Cloudflare Pages：`npx wrangler login`，再 `npx wrangler pages deploy build/web --project-name kitchen`。第一次上傳後會得到 `https://kitchen-xxx.pages.dev`。
3. 用系統管理員身分開 PowerShell，執行 `deploy\windows\install-tasks.ps1`：第一次會在 `D:\KitchenData\settings.ps1` 建立設定檔，填好 `CorsOrigin`（Pages 網址）與 `NgrokDomain` 後，再執行 `install-tasks.ps1 -NgrokAuthtoken <authtoken>`。
   - 會建立排程工作：`KitchenBackend`、`KitchenNgrok`（開機自動啟動、當掉 1 分鐘後重啟），以及 `KitchenBackup`（每天 03:00 備份，保留 30 份）。
4. 建立第一個管理者：`deploy\windows\create-user.ps1 <帳號> <名稱> admin <密碼>`，同事直接用帳號密碼登入（不再有邀請碼）。

### 注意

- 電腦要關閉睡眠（設定 → 系統 → 電源），否則 App 會連不上。
- 資料、備份、記錄檔都在 `D:\KitchenData`（只有系統管理員能讀）。照片在 `media` 資料夾，備份時會一併複製。備份用 `kitchen-backend backup <資料夾>`，不可以直接複製正在使用中的 `.db` 檔。
- ngrok 免費方案有流量上限（以 ngrok 官網為準），文字訊息影響不大；照片影片上線後要留意用量。
- `deploy/docker-compose.yml` 與 `Caddyfile` 是之後搬到有 Docker 的主機時用的備用設定。

## 同事安裝（PWA）

- **iPhone：** 用 Safari 開網址 → 分享 →「加入主畫面」。推播需要 iOS 16.4 以上，而且必須從主畫面圖示開啟。
- **Android：** 用 Chrome 開網址 → 選單 →「安裝應用程式」或「加入主畫面」。
