import 'dart:async';

import 'package:flutter/material.dart';

import '../theme.dart';

/// 內容置中並限制最大寬度（桌機寬螢幕）
class ContentWidth extends StatelessWidget {
  const ContentWidth({super.key, required this.child});
  final Widget child;

  @override
  Widget build(BuildContext context) =>
      Align(alignment: Alignment.topCenter, child: ConstrainedBox(constraints: const BoxConstraints(maxWidth: kMaxContentWidth), child: child));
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
        child: Column(mainAxisSize: MainAxisSize.min, children: [
          Icon(icon, size: kStateIconSize, color: theme.colorScheme.onSurfaceVariant),
          const SizedBox(height: Space.md),
          Text(title, style: theme.textTheme.titleMedium, textAlign: TextAlign.center),
          if (note != null) ...[
            const SizedBox(height: Space.xs),
            Text(note!, style: theme.textTheme.bodyMedium?.copyWith(color: theme.colorScheme.onSurfaceVariant), textAlign: TextAlign.center),
          ],
          if (onAction != null) ...[
            const SizedBox(height: Space.lg),
            OutlinedButton(onPressed: onAction, child: Text(actionLabel!)),
          ],
        ]),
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
          child: Container(height: Space.lg, decoration: BoxDecoration(color: color, borderRadius: BorderRadius.circular(Radii.sm))),
        );
    return Semantics(
      label: '載入中',
      child: ListView(
        padding: const EdgeInsets.all(Space.lg),
        children: [
          for (var i = 0; i < count; i++)
            Padding(
              padding: const EdgeInsets.only(bottom: Space.xl),
              child: Row(children: [
                CircleAvatar(backgroundColor: color),
                const SizedBox(width: Space.lg),
                Expanded(child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [bar(0.4), const SizedBox(height: Space.sm), bar(0.8)])),
              ]),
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
        body: StateMessage(
          icon: Icons.cloud_off_outlined,
          title: '連不上伺服器',
          note: '請確認網路，連上後會自動恢復',
          actionLabel: '重試',
          onAction: widget.onRetry,
        ),
      );
}
