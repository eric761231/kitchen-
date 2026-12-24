import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

/// 設計 Token：所有畫面的間距、圓角、顏色都從這裡取。規範見 .claude/skills/kitchen-ui。

/// 間距（4 的倍數）
abstract final class Space {
  static const double xs = 4;
  static const double sm = 8;
  static const double md = 12;
  static const double lg = 16;
  static const double xl = 24;
  static const double xxl = 32;
}

/// 圓角
abstract final class Radii {
  static const double sm = 8;
  static const double md = 12;
  static const double lg = 16;
}

/// 品牌主色（暖橘）
const Color kInk = Color(0xFF111215); // 最底層背景的深炭黑；也當亮色按鈕上的字色
/// 手機觸控游標：亮米黃
const Color kCursorCream = Color(0xFFFFF0B8);

/// 卡片：全深灰
const Color kCardGray = Color(0xFF1F2229);

/// 列表項目、輸入框的底色（比卡片亮一階）
const Color kSurfaceMid = Color(0xFF2A2E37);

/// 主按鈕與選取狀態：柔霧白
const Color kAccent = Color(0xFFECEEF2);

/// 深灰卡片上的次級面板／被強調的卡片底色
const Color kPanelRaised = Color(0xFF353A45);

/// 日曆格子維持炭灰底；人最多與休假只用狀態色文字，不整格塗亮色

/// 側邊選單寬度：只夠標誌、圖示與短標籤，避免佔滿手機畫面
const double kDrawerWidth = 176;

/// 最小觸控熱區
const double kMinTapSize = 48;

/// 毛玻璃：頁面上的半透明白。層次靠色塊，不畫邊線
final Color kGlassFill = Colors.white.withValues(alpha: 0.06);

/// 頁面背景漸層與兩團柔光（只給 GlassBackdrop 用）
const Color kBackdropTop = Color(0xFF15171B);
const Color kBackdropBottom = Color(0xFF0B0C0E);
final Color kGlowLight = const Color(0xFF6B7690).withValues(alpha: 0.22);
final Color kGlowDark = const Color(0xFF3B4357).withValues(alpha: 0.30);

/// 深灰卡片上的主動作按鈕（米黃底深黑字）；Filled 與 IconButton.filled 共用
ButtonStyle primaryActionStyle({bool compact = true}) => ButtonStyle(
  backgroundColor: const WidgetStatePropertyAll(kAccent),
  foregroundColor: const WidgetStatePropertyAll(kInk),
  minimumSize: compact ? const WidgetStatePropertyAll(Size(0, 48)) : null,
);

/// 危險動作（丟掉、清除）：錯誤色底配 onError 字
ButtonStyle dangerActionStyle(ColorScheme cs) =>
    FilledButton.styleFrom(backgroundColor: cs.error, foregroundColor: cs.onError, minimumSize: const Size(96, 48));

const Color kBrandOrange = Color(0xFFC94F22);

/// 內容最大寬度（桌機寬螢幕時置中）
const double kMaxContentWidth = 600;

/// 空白／錯誤狀態的主圖示大小
const double kStateIconSize = 40;

/// 對話中照片的最大寬度
const double kPhotoBubbleWidth = 260;

/// 通報卡片上的縮圖大小
const double kTaskThumbSize = 72;

/// 人名頭像直徑
const double kAvatarSize = 36;

/// 月曆格的高度
const double kCalendarCellHeight = 64;

/// 登記冰箱物品時，照片預覽的高度
const double kFridgePreviewHeight = 160;

/// 單一狀態的配色：前景（文字、圖示）＋底色（標籤背景）
class StatusTone {
  const StatusTone(this.foreground, this.background);
  final Color foreground;
  final Color background;
}

/// 事項狀態色。必須搭配圖示與文字使用，不能只靠顏色。
@immutable
class StatusColors extends ThemeExtension<StatusColors> {
  const StatusColors({required this.pending, required this.ordered, required this.done, required this.danger});

  final StatusTone pending; // 待處理
  final StatusTone ordered; // 已叫貨
  final StatusTone done; // 已到貨／完成
  final StatusTone danger; // 過期／危險

  static StatusColors from(ColorScheme cs) => StatusColors(
    pending: const StatusTone(Color(0xFFFBBF24), Color(0x29FBBF24)),
    ordered: const StatusTone(Color(0xFF7DB3FF), Color(0x297DB3FF)),
    done: const StatusTone(Color(0xFF4ADE80), Color(0x294ADE80)),
    danger: const StatusTone(Color(0xFFF87171), Color(0x29F87171)),
  );

  @override
  StatusColors copyWith({StatusTone? pending, StatusTone? ordered, StatusTone? done, StatusTone? danger}) =>
      StatusColors(pending: pending ?? this.pending, ordered: ordered ?? this.ordered, done: done ?? this.done, danger: danger ?? this.danger);

  @override
  StatusColors lerp(ThemeExtension<StatusColors>? other, double t) => t < 0.5 ? this : (other as StatusColors? ?? this);
}

extension ThemeTokens on BuildContext {
  StatusColors get status => Theme.of(this).extension<StatusColors>()!;
}

ThemeData buildTheme() {
  // 品牌色：暖橘（食慾）為主、青綠為輔、芥末黃點綴；背景是暖米白，卡片純白，扁平無陰影
  final cs = ColorScheme.fromSeed(seedColor: kBrandOrange, brightness: Brightness.dark).copyWith(
    primary: kAccent,
    onPrimary: kInk,
    primaryContainer: kPanelRaised,
    onPrimaryContainer: const Color(0xFFF2F3F5),
    secondary: const Color(0xFFB4B8C0),
    onSecondary: kInk,
    secondaryContainer: kPanelRaised,
    onSecondaryContainer: const Color(0xFFF2F3F5),
    tertiary: const Color(0xFFFBBF24),
    tertiaryContainer: const Color(0xFF3A3010),
    onTertiaryContainer: const Color(0xFFFBD971),
    error: const Color(0xFFF87171),
    onError: kInk,
    errorContainer: const Color(0xFF4A2024),
    onErrorContainer: const Color(0xFFFFB4AB),
    surface: kInk,
    onSurface: const Color(0xFFF2F3F5),
    onSurfaceVariant: const Color(0xFF9EA4B0),
    surfaceContainerLowest: kInk,
    surfaceContainerLow: kCardGray,
    surfaceContainer: kSurfaceMid,
    surfaceContainerHigh: kPanelRaised,
    surfaceContainerHighest: const Color(0xFF323744),
    outline: const Color(0x3DFFFFFF),
    outlineVariant: const Color(0x14FFFFFF),
    inverseSurface: kAccent,
    onInverseSurface: kInk,
  );
  final shape = RoundedRectangleBorder(borderRadius: BorderRadius.circular(Radii.md));
  final bigShape = RoundedRectangleBorder(borderRadius: BorderRadius.circular(Radii.lg));
  final base = ThemeData(colorScheme: cs, useMaterial3: true, brightness: Brightness.dark);
  // 標題統一加粗一級，層級靠字重而不是放大字體
  final text = base.textTheme.copyWith(
    titleLarge: base.textTheme.titleLarge?.copyWith(fontWeight: FontWeight.w700),
    titleMedium: base.textTheme.titleMedium?.copyWith(fontWeight: FontWeight.w600),
    titleSmall: base.textTheme.titleSmall?.copyWith(fontWeight: FontWeight.w600, color: cs.onSurfaceVariant),
  );
  return base.copyWith(
    textTheme: text,
    // 滑鼠移上去的回饋：所有可點的東西都會淡淡變色，游標變手指
    hoverColor: cs.primary.withValues(alpha: 0.08),
    focusColor: cs.primary.withValues(alpha: 0.12),
    tooltipTheme: TooltipThemeData(
      waitDuration: const Duration(milliseconds: 350),
      decoration: BoxDecoration(color: cs.inverseSurface, borderRadius: BorderRadius.circular(Radii.sm)),
      textStyle: text.labelMedium?.copyWith(color: cs.onInverseSurface),
      padding: const EdgeInsets.symmetric(horizontal: Space.md, vertical: Space.xs),
    ),
    scaffoldBackgroundColor: cs.surface,
    drawerTheme: const DrawerThemeData(width: kDrawerWidth, backgroundColor: kCardGray),
    extensions: [StatusColors.from(cs)],
    // 頂欄：品牌橘底白字，一眼認得出是飽胃站
    appBarTheme: AppBarTheme(
      backgroundColor: cs.surface,
      foregroundColor: cs.onSurface,
      surfaceTintColor: Colors.transparent,
      scrolledUnderElevation: 0,
      systemOverlayStyle: SystemUiOverlayStyle.light,
      iconTheme: IconThemeData(color: cs.onSurface),
      actionsIconTheme: IconThemeData(color: cs.onSurface),
      titleTextStyle: text.titleLarge?.copyWith(color: cs.onSurface),
    ),
    badgeTheme: const BadgeThemeData(backgroundColor: Color(0xFFFFD166), textColor: Color(0xFF2B2622)),
    // 卡片：深炭灰＋細亮邊線，不用陰影
    cardTheme: CardThemeData(
      elevation: 0,
      color: kCardGray,
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(Radii.lg)),
      margin: EdgeInsets.zero,
    ),
    navigationBarTheme: NavigationBarThemeData(
      backgroundColor: cs.surfaceContainerLow,
      surfaceTintColor: Colors.transparent,
      elevation: 0,
      height: 68,
      indicatorColor: cs.secondaryContainer,
      labelTextStyle: WidgetStateProperty.resolveWith(
        (states) => text.labelMedium?.copyWith(fontWeight: states.contains(WidgetState.selected) ? FontWeight.w700 : FontWeight.w500),
      ),
    ),
    bottomSheetTheme: BottomSheetThemeData(
      backgroundColor: cs.surfaceContainer,
      surfaceTintColor: Colors.transparent,
      shape: const RoundedRectangleBorder(borderRadius: BorderRadius.vertical(top: Radius.circular(28))),
    ),
    tabBarTheme: TabBarThemeData(
      labelStyle: text.titleSmall?.copyWith(color: cs.primary),
      unselectedLabelStyle: text.titleSmall,
      dividerColor: Colors.transparent,
    ),
    inputDecorationTheme: InputDecorationTheme(
      filled: true,
      fillColor: cs.surfaceContainer,
      border: OutlineInputBorder(borderRadius: BorderRadius.circular(Radii.md), borderSide: BorderSide.none),
      enabledBorder: OutlineInputBorder(borderRadius: BorderRadius.circular(Radii.md), borderSide: BorderSide.none),
      focusedBorder: OutlineInputBorder(
        borderRadius: BorderRadius.circular(Radii.md),
        borderSide: BorderSide(color: cs.primary, width: 2),
      ),
      contentPadding: const EdgeInsets.symmetric(horizontal: Space.lg, vertical: Space.md),
    ),
    filledButtonTheme: FilledButtonThemeData(
      style: FilledButton.styleFrom(
        minimumSize: const Size.fromHeight(52),
        shape: bigShape,
        textStyle: text.labelLarge?.copyWith(fontWeight: FontWeight.w600),
      ),
    ),
    outlinedButtonTheme: OutlinedButtonThemeData(
      style: OutlinedButton.styleFrom(minimumSize: const Size(48, 48), shape: bigShape, side: BorderSide.none, backgroundColor: cs.surfaceContainer),
    ),
    segmentedButtonTheme: SegmentedButtonThemeData(
      style: SegmentedButton.styleFrom(
        side: BorderSide.none,
        backgroundColor: cs.surfaceContainer,
        selectedBackgroundColor: kPanelRaised,
        selectedForegroundColor: cs.onSurface,
      ),
    ),
    textButtonTheme: TextButtonThemeData(
      style: TextButton.styleFrom(minimumSize: const Size(48, 48), shape: shape),
    ),
    listTileTheme: const ListTileThemeData(
      contentPadding: EdgeInsets.symmetric(horizontal: Space.lg),
      minVerticalPadding: Space.md,
    ),
    dialogTheme: DialogThemeData(shape: bigShape, backgroundColor: cs.surfaceContainer),
    snackBarTheme: SnackBarThemeData(behavior: SnackBarBehavior.floating, shape: shape),
  );
}

/// 整個 App 已是深色主題，卡片內不需要再翻色；保留這個函式讓既有呼叫點不用改。
ThemeData darkCardTheme(ThemeData base) => base;
