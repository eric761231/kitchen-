import 'dart:async';
import 'dart:ui' show ImageFilter, PointerDeviceKind;

import 'package:flutter/material.dart';

import '../theme.dart';

/// 「10 分鐘前」「今天 16:30」「12/20 16:30」
String ago(DateTime t) {
  final now = DateTime.now();
  final d = now.difference(t);
  if (d.inMinutes < 1) return '剛剛';
  if (d.inMinutes < 60) return '${d.inMinutes} 分鐘前';
  String two(int n) => n.toString().padLeft(2, '0');
  final clock = '${two(t.hour)}:${two(t.minute)}';
  if (t.year == now.year && t.month == now.month && t.day == now.day) return '今天 $clock';
  return '${t.month}/${t.day} $clock';
}

/// 內容置中並限制最大寬度（桌機寬螢幕）
class ContentWidth extends StatelessWidget {
  const ContentWidth({super.key, required this.child});
  final Widget child;

  @override
  Widget build(BuildContext context) => Align(
    alignment: Alignment.topCenter,
    child: ConstrainedBox(
      constraints: const BoxConstraints(maxWidth: kMaxContentWidth),
      child: child,
    ),
  );
}

/// 空白或錯誤狀態：圖示＋說明＋下一步
class StateMessage extends StatelessWidget {
  const StateMessage({super.key, required this.icon, required this.title, this.note, this.actionLabel, this.onAction});
  final IconData icon;
  final String title;
  final String? note;
  final String? actionLabel;
  final VoidCallback? onAction;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Center(
      child: SingleChildScrollView(
        padding: const EdgeInsets.all(Space.xl),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            IconBadge(icon: icon, size: kStateIconSize + Space.lg),
            const SizedBox(height: Space.md),
            Text(title, style: theme.textTheme.titleMedium, textAlign: TextAlign.center),
            if (note != null) ...[
              const SizedBox(height: Space.xs),
              Text(
                note!,
                style: theme.textTheme.bodyMedium?.copyWith(color: theme.colorScheme.onSurfaceVariant),
                textAlign: TextAlign.center,
              ),
            ],
            if (onAction != null) ...[const SizedBox(height: Space.lg), OutlinedButton(onPressed: onAction, child: Text(actionLabel!))],
          ],
        ),
      ),
    );
  }
}

/// 與 [StateMessage] 相同的內容，但不置中、不捲動，可放進列表或下拉更新的區域
class StateMessageBody extends StatelessWidget {
  const StateMessageBody({super.key, required this.icon, required this.title, this.note});
  final IconData icon;
  final String title;
  final String? note;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Padding(
      padding: const EdgeInsets.all(Space.xl),
      child: Column(
        children: [
          IconBadge(icon: icon, size: kStateIconSize + Space.lg),
          const SizedBox(height: Space.md),
          Text(title, style: theme.textTheme.titleMedium, textAlign: TextAlign.center),
          if (note != null) ...[
            const SizedBox(height: Space.xs),
            Text(
              note!,
              style: theme.textTheme.bodyMedium?.copyWith(color: theme.colorScheme.onSurfaceVariant),
              textAlign: TextAlign.center,
            ),
          ],
        ],
      ),
    );
  }
}

/// 首次載入的骨架：灰色區塊佔位
class SkeletonList extends StatelessWidget {
  const SkeletonList({super.key, this.count = 2});
  final int count;

  @override
  Widget build(BuildContext context) {
    final color = Theme.of(context).colorScheme.surfaceContainerHigh;
    Widget bar(double widthFactor) => FractionallySizedBox(
      widthFactor: widthFactor,
      alignment: Alignment.centerLeft,
      child: Container(
        height: Space.lg,
        decoration: BoxDecoration(color: color, borderRadius: BorderRadius.circular(Radii.sm)),
      ),
    );
    return Semantics(
      label: '載入中',
      child: ListView(
        padding: const EdgeInsets.all(Space.lg),
        children: [
          for (var i = 0; i < count; i++)
            Padding(
              padding: const EdgeInsets.only(bottom: Space.xl),
              child: Row(
                children: [
                  CircleAvatar(backgroundColor: color),
                  const SizedBox(width: Space.lg),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        bar(0.4),
                        const SizedBox(height: Space.sm),
                        bar(0.8),
                      ],
                    ),
                  ),
                ],
              ),
            ),
        ],
      ),
    );
  }
}

/// 執行動作，失敗時以 SnackBar 說明
Future<void> runWithFeedback(BuildContext context, Future<void> Function() action, {String? success, required String Function(Object) describe}) async {
  final messenger = ScaffoldMessenger.of(context);
  try {
    await action();
    if (success != null) messenger.showSnackBar(SnackBar(content: Text(success)));
  } catch (e) {
    messenger.showSnackBar(SnackBar(content: Text(describe(e))));
  }
}

/// 啟動時連不上伺服器；每 10 秒自動重試
class OfflinePage extends StatefulWidget {
  const OfflinePage({super.key, required this.onRetry});
  final Future<void> Function() onRetry;

  @override
  State<OfflinePage> createState() => _OfflinePageState();
}

class _OfflinePageState extends State<OfflinePage> {
  late final Timer _timer;

  @override
  void initState() {
    super.initState();
    _timer = Timer.periodic(const Duration(seconds: 10), (_) => widget.onRetry());
  }

  @override
  void dispose() {
    _timer.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Scaffold(
    body: StateMessage(icon: Icons.cloud_off_outlined, title: '連不上伺服器', note: '請確認網路，連上後會自動恢復', actionLabel: '重試', onAction: widget.onRetry),
  );
}

/// 人名頭像：取第一個字，底色依名字固定（同一個人在每個畫面顏色一致）
class PersonAvatar extends StatelessWidget {
  const PersonAvatar(this.name, {super.key, this.size = kAvatarSize});
  final String name;
  final double size;

  @override
  Widget build(BuildContext context) {
    final hue = (name.runes.fold<int>(7, (h, r) => (h * 31 + r) % 360)).toDouble();
    return Semantics(
      label: name,
      excludeSemantics: true,
      child: CircleAvatar(
        radius: size / 2,
        backgroundColor: HSLColor.fromAHSL(1, hue, 0.45, 0.88).toColor(),
        child: Text(
          name.isEmpty ? '?' : String.fromCharCode(name.runes.first),
          style: Theme.of(context).textTheme.labelLarge?.copyWith(color: HSLColor.fromAHSL(1, hue, 0.55, 0.25).toColor(), fontWeight: FontWeight.w700),
        ),
      ),
    );
  }
}

/// 區塊標題：小字、次要色，上方留較大間距讓分組一眼可見
class SectionTitle extends StatelessWidget {
  const SectionTitle(this.title, {super.key, this.subtitle});
  final String title;
  final String? subtitle;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(title, style: theme.textTheme.titleMedium),
        if (subtitle != null) Text(subtitle!, style: theme.textTheme.bodyMedium?.copyWith(color: theme.colorScheme.onSurfaceVariant)),
      ],
    );
  }
}

/// 淡色圓底圖示：用在空白狀態、卡片前導圖示
class IconBadge extends StatelessWidget {
  const IconBadge({super.key, required this.icon, this.size = 48, this.tone});
  final IconData icon;
  final double size;
  final StatusTone? tone;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    return Container(
      width: size,
      height: size,
      decoration: BoxDecoration(color: tone?.background ?? cs.primaryContainer, shape: BoxShape.circle),
      child: Icon(icon, size: size * 0.5, color: tone?.foreground ?? cs.primary),
    );
  }
}

/// 可點的毛玻璃卡片：不畫邊線、不加色條；狀態交給卡片內的標籤。hover／按下時整張卡片微亮
class AccentCard extends StatelessWidget {
  const AccentCard({super.key, required this.child, this.onTap});
  final Widget child;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    return GlassBox(
      radius: Radii.lg,
      child: InkWell(onTap: onTap, child: child),
    );
  }
}

/// 統計小方塊：數字＋圖示＋名稱
class StatTile extends StatelessWidget {
  const StatTile({super.key, required this.icon, required this.label, required this.value, required this.tone});
  final IconData icon;
  final String label;
  final int value;
  final StatusTone tone;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Expanded(
      child: Semantics(
        label: '$label $value',
        excludeSemantics: true,
        child: Tooltip(
          message: label,
          child: DecoratedBox(
            decoration: BoxDecoration(color: tone.background, borderRadius: BorderRadius.circular(Radii.md)),
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: Space.md, vertical: Space.md),
              child: Column(
                children: [
                  Row(
                    mainAxisAlignment: MainAxisAlignment.center,
                    children: [
                      Icon(icon, size: Space.xl, color: tone.foreground),
                      const SizedBox(width: Space.sm),
                      Text(
                        '$value',
                        style: theme.textTheme.headlineSmall?.copyWith(color: tone.foreground, fontWeight: FontWeight.w700),
                      ),
                    ],
                  ),
                  const SizedBox(height: Space.xs),
                  Text(label, style: theme.textTheme.labelMedium?.copyWith(color: tone.foreground)),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// 一排統計小方塊
class StatBand extends StatelessWidget {
  const StatBand({super.key, required this.tiles});
  final List<StatTile> tiles;

  @override
  Widget build(BuildContext context) {
    return Row(
      children: [
        for (var i = 0; i < tiles.length; i++) ...[if (i > 0) const SizedBox(width: Space.sm), tiles[i]],
      ],
    );
  }
}

/// 毛玻璃：背景模糊＋半透明白＋亮邊線。用在卡片、氣泡
class GlassBox extends StatelessWidget {
  const GlassBox({super.key, required this.child, this.radius = Radii.lg, this.tint, this.border = true});
  final Widget child;
  final double radius;
  final Color? tint;
  final bool border;

  @override
  Widget build(BuildContext context) {
    final r = BorderRadius.circular(radius);
    return ClipRRect(
      borderRadius: r,
      child: BackdropFilter(
        filter: ImageFilter.blur(sigmaX: 14, sigmaY: 14),
        child: Theme(
          data: darkCardTheme(Theme.of(context)),
          child: Material(
            color: tint ?? kCardGray.withValues(alpha: 0.92),
            shape: RoundedRectangleBorder(borderRadius: r),
            clipBehavior: Clip.antiAlias,
            child: child,
          ),
        ),
      ),
    );
  }
}

/// 全頁背景：淺灰漸層加兩團柔光，讓毛玻璃有東西可以模糊
class GlassBackdrop extends StatelessWidget {
  const GlassBackdrop({super.key, required this.child});
  final Widget child;

  @override
  Widget build(BuildContext context) {
    return Stack(
      fit: StackFit.expand,
      children: [
        const DecoratedBox(
          decoration: BoxDecoration(
            gradient: LinearGradient(begin: Alignment.topLeft, end: Alignment.bottomRight, colors: [kBackdropTop, kBackdropBottom]),
          ),
        ),
        Positioned(top: -80, right: -60, child: _Glow(color: kGlowLight, size: 260)),
        Positioned(bottom: 80, left: -90, child: _Glow(color: kGlowDark, size: 300)),
        child,
      ],
    );
  }
}

class _Glow extends StatelessWidget {
  const _Glow({required this.color, required this.size});
  final Color color;
  final double size;

  @override
  Widget build(BuildContext context) => SizedBox.square(
    dimension: size,
    child: DecoratedBox(
      decoration: BoxDecoration(shape: BoxShape.circle, color: color),
      child: BackdropFilter(filter: ImageFilter.blur(sigmaX: 60, sigmaY: 60), child: const SizedBox.expand()),
    ),
  );
}

/// App 標誌：橘底湯鍋圖，與桌面圖示同一張
class AppLogo extends StatelessWidget {
  const AppLogo({super.key, required this.size});
  final double size;

  @override
  Widget build(BuildContext context) => ClipRRect(
    borderRadius: BorderRadius.circular(size * 0.22),
    child: Image.asset('assets/logo.png', width: size, height: size, semanticLabel: '飽胃站'),
  );
}

/// 手機專用游標：手指按下的地方出現亮米黃圓點，外圈帶細線光暈；放開後淡出。
/// 只回應觸控，滑鼠與觸控筆不顯示；不攔截任何點擊。
class TouchCursor extends StatefulWidget {
  const TouchCursor({super.key, required this.child});
  final Widget child;

  @override
  State<TouchCursor> createState() => _TouchCursorState();
}

class _TouchCursorState extends State<TouchCursor> {
  Offset? _pos;
  bool _down = false;

  void _track(PointerEvent e, {required bool down}) {
    if (e.kind != PointerDeviceKind.touch) return;
    setState(() {
      _pos = e.localPosition;
      _down = down;
    });
  }

  @override
  Widget build(BuildContext context) {
    const dot = 18.0;
    const ring = 40.0;
    return Listener(
      behavior: HitTestBehavior.translucent,
      onPointerDown: (e) => _track(e, down: true),
      onPointerMove: (e) => _track(e, down: true),
      onPointerUp: (e) => _track(e, down: false),
      onPointerCancel: (e) => _track(e, down: false),
      child: Stack(
        fit: StackFit.expand,
        children: [
          widget.child,
          if (_pos != null)
            Positioned(
              left: _pos!.dx - ring / 2,
              top: _pos!.dy - ring / 2,
              child: IgnorePointer(
                child: AnimatedOpacity(
                  opacity: _down ? 1 : 0,
                  duration: Duration(milliseconds: _down ? 80 : 450),
                  child: SizedBox.square(
                    dimension: ring,
                    child: DecoratedBox(
                      decoration: BoxDecoration(
                        shape: BoxShape.circle,
                        border: Border.all(color: kCursorCream, width: 1.5),
                        boxShadow: [BoxShadow(color: kCursorCream.withValues(alpha: 0.55), blurRadius: 14, spreadRadius: 1)],
                      ),
                      child: Center(
                        child: Container(
                          width: dot,
                          height: dot,
                          decoration: BoxDecoration(
                            shape: BoxShape.circle,
                            color: kCursorCream,
                            border: Border.all(color: kInk.withValues(alpha: 0.28)),
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            ),
        ],
      ),
    );
  }
}

/// 全深灰卡片：取代 Card，裡面的文字與圖示自動變淺色
class DarkCard extends StatelessWidget {
  const DarkCard({super.key, required this.child, this.color, this.clipBehavior = Clip.none});
  final Widget child;
  final Color? color;
  final Clip clipBehavior;

  @override
  Widget build(BuildContext context) => Theme(
    data: darkCardTheme(Theme.of(context)),
    child: Card(
      elevation: 0,
      color: color ?? kCardGray,
      clipBehavior: clipBehavior,
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(Radii.lg)),
      child: child,
    ),
  );
}

/// 防重複送出：同一個 key 進行中時，再按一次會被忽略，按鈕也會停用
class InFlight {
  InFlight._();
  static final ValueNotifier<Set<String>> _keys = ValueNotifier(<String>{});
  static Listenable get listenable => _keys;
  static bool has(String key) => _keys.value.contains(key);

  static Future<void> run(String key, Future<void> Function() action) async {
    if (has(key)) return;
    _keys.value = {..._keys.value, key};
    try {
      await action();
    } finally {
      _keys.value = {..._keys.value}..remove(key);
    }
  }
}

/// 清單在上、主要動作固定在最下方（單手好按）
class BottomAction extends StatelessWidget {
  const BottomAction({super.key, required this.child, required this.action});
  final Widget child;
  final Widget action;

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.stretch,
    children: [
      Expanded(child: child),
      Padding(padding: const EdgeInsets.fromLTRB(Space.lg, Space.sm, Space.lg, Space.lg), child: action),
    ],
  );
}
