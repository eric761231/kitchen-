---
name: kitchen-ui
description: 辦公室廚房 App（Flutter PWA，app/）的 UI/UX 設計規範與驗收流程。只要在 app/ 新增或修改畫面、元件、表單、對話框、分頁、聊天介面、小助手卡片，或調整配色、間距、字級、動線，都要先載入這份 skill；也用於審查既有畫面是否一致、是否好用。涵蓋資訊架構與互動流程、設計 Token（app/lib/theme.dart）、視覺層級、載入／空白／錯誤狀態、防呆確認、無障礙與觸控熱區驗收。
---

# 辦公室廚房 UI/UX 規範

使用情境決定一切：**5 位同事、用手機、常常單手、在廚房邊走邊用、網路可能慢（經 ngrok）**。介面要讓人 3 秒內看懂、2 次點擊內完成常用操作。

工作順序固定為四步，不要跳過前兩步直接寫畫面。

## 步驟 1：先想流程與資訊架構

動手寫 Widget 前，先用幾行文字寫出：

1. **這個畫面為誰、解決什麼事？** 一句話。說不出來就是不需要這個畫面。
2. **使用者動線**：從哪裡進來 → 做什麼 → 完成後去哪裡。標出點擊數。
3. **放在哪一層**：對照 [references/ia.md](references/ia.md) 的頁面地圖，新功能優先放進既有分頁，不新增第 6 個分頁。

硬性規則：
- 常用操作（缺貨回報、回覆小助手卡片、冰箱登記）從主畫面起 **≤ 2 次點擊進入操作或開相機**；拍照、權限與必要的人工確認另計。
- 頁面層級最多 3 層（分頁 → 列表 → 詳細）。更深就是設計錯了。
- 每個畫面只有 **一個主要動作**（FilledButton 或 FAB）；其他動作降級為次要按鈕或選單。
- 小助手卡片上的按鈕就要能完成動作，不要再跳轉到別頁。

## 步驟 2：只用設計 Token

所有顏色、間距、圓角、字級都來自 `app/lib/theme.dart`，**禁止在 Widget 裡寫死數值或色碼**。細節見 [references/visual.md](references/visual.md)。

| 類別 | 用法 |
|---|---|
| 間距 | `Space.xs/sm/md/lg/xl/xxl`（4、8、12、16、24、32） |
| 圓角 | `Radii.sm/md/lg` |
| 文字 | `Theme.of(context).textTheme.*`，不自訂 fontSize |
| 顏色 | `Theme.of(context).colorScheme.*`；狀態色用 `context.status`（待處理／已叫貨／已到貨／過期） |

需要新 Token 時，先加到 `theme.dart` 並說明用途，再使用。

## 步驟 3：用層級取代裝飾

- **層級靠字重、顏色深淺、留白建立**，不是靠放大字體或加框線。次要資訊用 `onSurfaceVariant`，不要用更小的字。
- **分組靠底色落差與間距**（`surfaceContainer` 系列＋`Space.lg`），少用 `Divider` 和外框。
- **先做灰階版**：沒有主色也要看得懂層級，最後才把主色用在唯一的主要動作與選取狀態。
- 色彩、材質與卡片樣式以 [kitchen-ui-design](../kitchen-ui-design/SKILL.md) 為唯一來源；操作辨識與無障礙要求不被視覺風格覆蓋。
- 中文排版：不調 letterSpacing；內文行高維持主題預設；標點用全形；按鈕文字是動詞（「回報缺貨」而非「確定」）。
- 狀態不能只靠顏色表達，要 **圖示＋文字＋顏色** 三者並用。

## 步驟 4：狀態與驗收

每個會載入資料的畫面都必須處理四種狀態：**載入中、空白、錯誤、有資料**。寫法與文案範例見 [references/ux-checklist.md](references/ux-checklist.md)。

完成畫面後，逐條跑 [references/ux-checklist.md](references/ux-checklist.md) 的驗收清單，並在回報時列出：
- 動線與點擊數
- 四種狀態是否都處理
- 未通過或刻意略過的項目及原因

最後執行 `cd app && flutter analyze`，必須沒有問題。
