import 'dart:async';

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
            Icon(icon, size: kStateIconSize, color: theme.colorScheme.onSurfaceVariant),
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
          Icon(icon, size: kStateIconSize, color: theme.colorScheme.onSurfaceVariant),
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
