# 視覺規範（對應 app/lib/theme.dart）

## 間距：4 的倍數

| Token | 值 | 用途 |
|---|---|---|
| `Space.xs` | 4 | 圖示與文字之間 |
| `Space.sm` | 8 | 同一組內元素之間 |
| `Space.md` | 12 | 表單欄位之間 |
| `Space.lg` | 16 | 畫面左右邊距、卡片內距 |
| `Space.xl` | 24 | 區塊與區塊之間 |
| `Space.xxl` | 32 | 頁面頂部大標題前後 |

組內距離必須小於組間距離，讓分組一眼可見。

## 圓角

`Radii.sm`（8，標籤、小按鈕）、`Radii.md`（12，輸入框、卡片）、`Radii.lg`（16，底部面板、對話框）。同一畫面不要混用三種以上。

## 顏色

品牌名「飽胃站」。主色為暖橘 `kBrandOrange`（#C94F22，食慾感）、輔色青綠（secondary）、點綴芥末黃（tertiary）；背景是暖米白，卡片純白＋細邊線，扁平無陰影。色票在 `buildTheme()` 以 `ColorScheme.fromSeed(...).copyWith(...)` 明確指定，Widget 一律取 `colorScheme`，不寫死色碼。

四層結構：

| 層 | ColorScheme | 用途 |
|---|---|---|
| 背景 | `surface` | 頁面底色 |
| 表面 | `surfaceContainerLow` / `surfaceContainer` / `surfaceContainerHigh` | 卡片、分組、輸入框底色，越重要越高 |
| 邊線 | `outlineVariant` | 只在底色無法區分時使用 |
| 文字 | `onSurface`（主要）／`onSurfaceVariant`（次要） | 不用透明度自製灰色 |

狀態色（`context.status`，每種都有前景與底色，必須搭配圖示與文字）：

| 狀態 | Token | 圖示 |
|---|---|---|
| 待處理 | `pending` | `Icons.schedule` |
| 已叫貨 | `ordered` | `Icons.local_shipping_outlined` |
| 已到貨／完成 | `done` | `Icons.check_circle_outline` |
| 過期／危險 | `danger` | `Icons.error_outline` |

## 字級

只用 Material 3 `textTheme`：
- 頁面標題：`titleLarge`（AppBar 已套用）
- 區塊標題：`titleMedium`
- 內文：`bodyLarge`（列表主文字）、`bodyMedium`（說明）
- 輔助：`labelMedium`（時間、標籤），顏色用 `onSurfaceVariant`

一個畫面最多 3 種字級。強調用 `fontWeight: FontWeight.w600`，不要放大。

## 元件慣例

- 主要按鈕：`FilledButton`，全寬，高度 48 以上（主題已設定）。
- 次要：`OutlinedButton` 或 `TextButton`。危險動作的確認按鈕用 `colorScheme.error`。
- 列表：`ListTile`，左側圖示、右側狀態標籤；不要在每列之間加 `Divider`，改用 `Space.sm` 間距或分組底色。
- 卡片：`Card` elevation 0、底色 `surfaceContainerLow`、圓角 `Radii.md`（主題已設定）。
- 輸入框：主題已設定 filled＋圓角，Widget 只給 `labelText`、`helperText`、`errorText`。
