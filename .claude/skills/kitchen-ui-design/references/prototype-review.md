# UI 原型實作與測試紀錄（2026-12-23，已撤回）

## 狀態與使用方式

本紀錄保存本次對話中短暫實作的修改、測試設計與觀察，供後續實作重用。使用者澄清範圍為「優化計劃與 skill」後，App 程式碼已全部還原，臨時測試及截圖已刪除。以下不是目前 App 的功能，也不是新計劃的驗收結果。

原型使用底部五分頁；目前計劃建議保留上方導覽並提供常用直達入口。只能沿用測試方法與可用的元件修改，不能把底部導覽測試結果套用到尚未實作的上方方案。

## 原型曾修改的內容

| 檔案 | 原型修改 | 後續可沿用／需調整 |
|---|---|---|
| `app/lib/pages/home_page.dart` | 以 NavigationBar 顯示聊天、冰箱、耗材、行程、待辦；保留設定按鈕；用 `_lastTab` 記錄從設定返回的分頁；鍵盤出現時隱藏底部導覽；保留 IndexedStack | 直達入口、設定返回與保留分頁狀態的思路可重用；底部導覽不沿用為既定方案 |
| `app/lib/pages/fridge_page.dart` | 登記按鈕改為圖示＋「登記物品」；我的／全部／歸檔顯示文字；以 `_registering` 防止重複開相機，finally 復原狀態；清除確認按鈕使用 error/onError | 可重用，但開相機、讀取照片與登記失敗應分別處理，不能全部誤報為相機權限問題 |
| `app/lib/pages/fridge_card.dart` | 到期標籤顯示完整方向；用 Flexible 容納文字；操作列由 Row 改 Wrap；「丟掉／保留到…／我拿走了」顯示文字；危險確認用錯誤色 | 可重用；完整卡片含照片、長名稱及多個操作的 200% 字體尚未驗證 |
| `app/lib/pages/tasks.dart` | StatusChip 顯示狀態文字；採買處理改用 FilledButton.icon，直接顯示「已叫貨／已到貨」；米黃底配深黑字 | 可重用；送出中的防重複及失敗回復仍需獨立測試 |
| `app/lib/pages/login_page.dart` | hintText 改 labelText；登入按鈕顯示「登入」；`_submit()` 開頭加入 `_busy` 防重入 | 可重用；本次未測真正登入、連按、欄位錯誤焦點或密碼管理器 |
| `app/lib/pages/report_page.dart` | `_scanning` 時停用其他品項與新增入口；空紀錄改成有文字及下一步提示的空白狀態 | 可重用；尚未驗證相機等待階段、辨識失敗、重試及取消的完整互斥 |
| `app/lib/pages/widgets.dart` | StatTile 改成 Column，內含圖示／數字 Wrap 及短標籤；保持 tooltip 與語意 | 可重用；本次只以測試資料 2／12／25 驗證放大排版 |
| `app/lib/theme.dart` | 修正舊橘色主題註解；局部深色主題增加 `onError: kInk`，與淺紅 error 配對 | 可重用；未做完整對比量測，也沒有改成全深色主題 |

### 可重用的實作骨架（文件示例，非現有程式碼）

到期資訊應使用已存在的完整 `label`，不要另取 `d.abs()` 省略方向：

```dart
Row(
  mainAxisSize: MainAxisSize.min,
  children: [
    Icon(icon, size: Space.lg, color: tone.foreground),
    const SizedBox(width: Space.xs),
    Flexible(
      child: Text(
        label, // 明天到期、已過期1天、到期日待確認等
        style: Theme.of(context).textTheme.labelMedium?.copyWith(
          color: tone.foreground,
          fontWeight: FontWeight.w600,
        ),
      ),
    ),
  ],
)
```

拍照與登記的互斥邊界應涵蓋相機、讀檔及確認表單；錯誤文案須按階段區分：

```dart
if (_registering) return;
setState(() => _registering = true);
try {
  // 開相機；取消則 return。
  // 讀照片後確認 mounted，再開登記表單。
  // 真正儲存成功後才顯示成功訊息。
} finally {
  if (mounted) setState(() => _registering = false);
}
```

卡片多個操作採 Wrap，文字放大時可換行；主要動作的最小寬度不設為全寬：

```dart
FilledButton.icon(
  style: FilledButton.styleFrom(
    backgroundColor: kCursorCream,
    foregroundColor: kInk,
    minimumSize: const Size(0, 48),
  ),
  onPressed: onAction,
  icon: const Icon(Icons.shopping_basket_outlined),
  label: const Text('我拿走了'),
)
```

以上片段只保留結構，整合時仍需依現有 context、狀態、例外及 Token 調整，不能當成完整修補。

## 實際執行過的測試

臨時檔名為 `app/test/ui_design_test.dart`，已撤回。最後一次執行顯示 **4 項測試全部通過**。

| 測試 | 方法與斷言 | 能證明的範圍 |
|---|---|---|
| 360 寬導覽及設定返回 | viewport 360×900、devicePixelRatio=1；依序點五個 NavigationDestination，檢查 selectedIndex；冰箱頁可找到「登記物品」，耗材頁可找到「缺什麼？」；從待辦進設定，再返回檢查 index=4；每次切換檢查 tester.takeException() | 原型底部導覽及空資料畫面在該測試環境可切換；**沒有點登記按鈕或開相機** |
| 430 寬導覽及設定返回 | 同上，viewport 430×900 | 同上；不代表 390、桌機或手機實機通過 |
| 200% 文字狀態元件 | viewport 360×900；TextScaler.linear(2)；建構昨天到期、明天到期的 FridgeItem；顯示 ExpiryChip、ordered StatusChip、三個 StatTile；檢查「已過期1天／明天到期／已叫貨」及無 layout exception | 只驗證這些獨立元件與樣本；**不是全 App 或完整卡片的 200% 驗收** |
| 登入欄位與動作辨識 | SharedPreferences.setMockInitialValues({})；檢查 FilledButton 具有「登入」，兩個 TextField 的 decoration.labelText 分別是帳號／密碼 | 靜態標籤存在；未測帳密送出、登入成功／失敗或鍵盤遮擋 |

### 測試替身設定

- `PreviewSession extends Session`，提供測試同事；覆寫 `loggedIn => false`，避免連線重試計時器。
- `wsUri` 直接拋出 UnsupportedError，沒有連到真實 WebSocket。
- `send(String method, String path, {Object? body})` 回傳下列空資料，其他路徑拋 ApiException(503)：
  - `/api/fridge`：`{'items': [], 'ocr': false}`。
  - `/api/tasks`：`{'tasks': [], 'items': [{'name': '洗碗精', 'icon': '🧴'}]}`。
  - `/api/calendar...`：`{'days': [], 'staff': 5, 'members': []}`。
  - `/api/snacks/suggest`：`{'suggestions': [], 'scheduled': []}`。
- 測試不使用真實帳號、後端、相機或推播。空資料與離線提示不能證明實際有資料時的排版及交易正確。
- 測試結束以 `pumpWidget(SizedBox.shrink())` dispose 首頁，避免 ChatStore 的計時器殘留。

### 重建測試時的注意事項

- Session.send 的 body 型別是 **Object?**，不是 Map<String, dynamic>?；第一次原型測試曾因覆寫型別不符而編譯失敗，修正後通過。
- 不必照搬整個原型測試。新上方導覽應改用對應入口的 finder，並增加第二次點擊呼叫相機的 mock 驗證；不能只檢查按鈕存在就宣稱已驗證 2 次開相機。
- 另外補：切頁保留聊天草稿與捲動位置、已有通報只查看進度、取消拍照、重複點擊、辨識中停用、失敗重試、危險確認與復原。

## 工具、命令與實際結果

使用的既有 SDK：`C:/Users/eric7/dev/flutter-3.47.9/flutter`。此機 PATH 原先找不到 flutter，並非未安裝 SDK。

| 檢查 | 結果與限制 |
|---|---|
| Dart formatter | 修改的 9 個 Dart 檔（8 個產品檔＋1 個臨時測試）均以 `format -l 160` 完成格式化；部分受限執行在格式化後因 SDK 遙測檔權限錯誤而以非 0 結束，不應把它描述為完整命令成功 |
| Flutter analyze | 在英文 junction 路徑曾得到 `No issues found!`，當時尚未加入最後的測試輔助程式 |
| 最後一輪 analyze | 報 1 個 unnecessary_import（測試中的 dart:typed_data）；該 import 隨後移除，但撤回前**沒有再次跑 analyze**。不可寫成最終版本零問題已驗證 |
| Flutter widget test | 修正 Session.send 型別後，4 項全數通過；加入中文字型的截圖輔助後再次執行，仍 4 項全數通過 |
| Web build | **沒有執行**；先前進度提到預計編譯，不能據此記為通過 |
| 真實瀏覽器／iPhone／Android | **沒有執行本次原型驗收** |

英文 junction 曾建立於 `C:/Users/eric7/AppData/Local/Temp/kitchen-ui-review-20261223`，指向同一專案；僅作本機路徑替代，不是獨立 checkout。重跑前先確認連結仍存在且目標正確。命令示意：

```powershell
# 在英文連結的 app 目錄；測試檔須先依新計劃重建。
& C:/Users/eric7/dev/flutter-3.47.9/flutter/bin/flutter.bat analyze --no-pub
& C:/Users/eric7/dev/flutter-3.47.9/flutter/bin/flutter.bat test --no-pub test/ui_design_test.dart
```

中文原始路徑的 Flutter analyze 曾發生 LSP JSON `FormatException: Unterminated string`，改用英文 junction 後分析成功。受限執行另遇 `.dart-tool` 遙測寫入權限問題；這與原始碼分析問題應分開記錄。

## 截圖嘗試與限制

- 臨時測試曾用 RepaintBoundary.toImage() 輸出 16 張 PNG 至 `app/build/ui-review/`：360／430 寬度各聊天初始、五個分頁、設定共 14 張，另有登入及獨立狀態元件的 200% 圖各 1 張。
- 透過 `UI_REVIEW_CAPTURE=1` 開啟截圖；以 FontLoader 載入本機 `C:/Windows/Fonts/msjh.ttc` 為 ReviewCJK，再套用測試用文字主題。
- 實際目視開啟的只有 360 寬冰箱空白畫面與 200% 狀態元件圖，**沒有逐張檢視全部 16 張**。
- 這兩張可見部分文字與 Material 圖示呈現方框：截圖環境未完整載入 MaterialIcons，且部分控制項保留測試預設字型。不能據此判定產品圖示故障，也不能當作完整視覺通過證據。
- 撤回原型時這 16 張截圖已清除，沒有可引用的圖片附件；本紀錄保留的是產生方法與限制。後續應載入完整字型／圖示資源或使用真實瀏覽器截圖，再逐頁驗收。

## 交接結論

已保留可重用的元件結構、防重入方式、測試案例、替身回應格式、工具路徑與踩坑。後續依新計劃實作後，須重新驗證；不可把本紀錄列為上方導覽、完整拍照流程或全深色主題已通過的證據。
