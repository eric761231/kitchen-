import 'package:flutter/material.dart';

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

/// 內容最大寬度（桌機寬螢幕時置中）
const double kMaxContentWidth = 600;

/// 空白／錯誤狀態的主圖示大小
const double kStateIconSize = 40;

/// 對話中照片的最大寬度
const double kPhotoBubbleWidth = 260;

/// 通報卡片上的縮圖大小
const double kTaskThumbSize = 72;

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
    pending: const StatusTone(Color(0xFF8A5300), Color(0xFFFFE8C7)),
    ordered: StatusTone(cs.onSecondaryContainer, cs.secondaryContainer),
    done: const StatusTone(Color(0xFF1B6B2F), Color(0xFFD5F0D9)),
    danger: StatusTone(cs.onErrorContainer, cs.errorContainer),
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
  final cs = ColorScheme.fromSeed(seedColor: Colors.teal);
  final shape = RoundedRectangleBorder(borderRadius: BorderRadius.circular(Radii.md));
  return ThemeData(
    colorScheme: cs,
    useMaterial3: true,
    extensions: [StatusColors.from(cs)],
    cardTheme: CardThemeData(elevation: 0, color: cs.surfaceContainerLow, shape: shape, margin: EdgeInsets.zero),
    inputDecorationTheme: InputDecorationTheme(
      filled: true,
      fillColor: cs.surfaceContainerHighest.withValues(alpha: 0.5),
      border: OutlineInputBorder(borderRadius: BorderRadius.circular(Radii.md), borderSide: BorderSide.none),
      enabledBorder: OutlineInputBorder(borderRadius: BorderRadius.circular(Radii.md), borderSide: BorderSide.none),
      focusedBorder: OutlineInputBorder(
        borderRadius: BorderRadius.circular(Radii.md),
        borderSide: BorderSide(color: cs.primary, width: 2),
      ),
      contentPadding: const EdgeInsets.symmetric(horizontal: Space.lg, vertical: Space.md),
    ),
    filledButtonTheme: FilledButtonThemeData(
      style: FilledButton.styleFrom(minimumSize: const Size.fromHeight(48), shape: shape),
    ),
    outlinedButtonTheme: OutlinedButtonThemeData(
      style: OutlinedButton.styleFrom(minimumSize: const Size(48, 48), shape: shape),
    ),
    textButtonTheme: TextButtonThemeData(style: TextButton.styleFrom(minimumSize: const Size(48, 48))),
    listTileTheme: const ListTileThemeData(
      contentPadding: EdgeInsets.symmetric(horizontal: Space.lg),
      minVerticalPadding: Space.md,
    ),
    dialogTheme: DialogThemeData(shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(Radii.lg))),
    snackBarTheme: const SnackBarThemeData(behavior: SnackBarBehavior.floating),
  );
}
