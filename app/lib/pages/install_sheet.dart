import 'package:flutter/material.dart';

import '../install/install.dart';
import '../theme.dart';

bool get showInstallButton {
  final platform = installPlatform();
  return platform == 'ios' || platform == 'ios-other' || platform == 'android';
}

Future<void> openInstallHelp(BuildContext context) async {
  final platform = installPlatform();
  if (platform == 'android' && canPromptInstall()) {
    final outcome = await promptInstall();
    if (!context.mounted) return;
    if (outcome == 'accepted') {
      ScaffoldMessenger.of(context).showSnackBar(const SnackBar(content: Text('已開始安裝，完成後可從主畫面開啟')));
      return;
    }
  }
  if (!context.mounted) return;
  await showModalBottomSheet<void>(
    context: context,
    showDragHandle: true,
    builder: (_) => InstallSheet(platform: platform),
  );
}

/// 方形底＋向下箭頭，登入頁與設定頁共用。
class InstallGlyph extends StatelessWidget {
  const InstallGlyph({super.key});

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    return ExcludeSemantics(
      child: SizedBox.square(
        dimension: kMinTapSize,
        child: DecoratedBox(
          decoration: BoxDecoration(color: cs.surfaceContainerHigh, borderRadius: BorderRadius.circular(Radii.sm)),
          child: Center(child: Icon(Icons.arrow_downward, color: cs.onSurface)),
        ),
      ),
    );
  }
}

class InstallButton extends StatelessWidget {
  const InstallButton({super.key});

  @override
  Widget build(BuildContext context) {
    if (!showInstallButton) return const SizedBox.shrink();
    final theme = Theme.of(context);
    return Center(
      child: TextButton(
        onPressed: () => openInstallHelp(context),
        style: TextButton.styleFrom(
          minimumSize: const Size(kMinTapSize, kMinTapSize),
          padding: const EdgeInsets.symmetric(horizontal: Space.sm, vertical: Space.xs),
        ),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            const InstallGlyph(),
            const SizedBox(height: Space.xs),
            Text('安裝到手機', style: theme.textTheme.labelLarge?.copyWith(color: theme.colorScheme.onSurfaceVariant)),
          ],
        ),
      ),
    );
  }
}

class InstallSheet extends StatelessWidget {
  const InstallSheet({super.key, required this.platform});
  final String platform;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final steps = switch (platform) {
      'ios' => const ['點 Safari 下方的「分享」', '向下滑，點「加入主畫面」', '點「新增」，之後從主畫面圖示開啟'],
      'ios-other' => const ['請改用 Safari 開啟這個網址', '點 Safari 下方的「分享」', '點「加入主畫面」，再從主畫面圖示開啟'],
      _ => const ['點 Chrome 右上角選單', '點「安裝應用程式」或「加入主畫面」', '確認安裝後，從主畫面圖示開啟'],
    };
    final title = switch (platform) {
      'ios' => '把飽胃站加到主畫面',
      'ios-other' => '請用 Safari 安裝',
      _ => '把飽胃站安裝到手機',
    };
    return SafeArea(
      child: Padding(
        padding: const EdgeInsets.fromLTRB(Space.lg, 0, Space.lg, Space.xl),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(title, style: theme.textTheme.titleLarge),
            const SizedBox(height: Space.sm),
            Text(
              platform.startsWith('ios') ? '請在 Safari 依這三步加入主畫面。' : '若沒有出現系統安裝視窗，請依下面步驟操作。',
              style: theme.textTheme.bodyMedium?.copyWith(color: theme.colorScheme.onSurfaceVariant),
            ),
            const SizedBox(height: Space.lg),
            for (var i = 0; i < steps.length; i++) ...[
              Row(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  IconBadgeStep(index: i + 1),
                  const SizedBox(width: Space.md),
                  Expanded(child: Text(steps[i], style: theme.textTheme.bodyLarge)),
                ],
              ),
              if (i != steps.length - 1) const SizedBox(height: Space.md),
            ],
          ],
        ),
      ),
    );
  }
}

class IconBadgeStep extends StatelessWidget {
  const IconBadgeStep({super.key, required this.index});
  final int index;

  @override
  Widget build(BuildContext context) {
    return Container(
      width: Space.xxl,
      height: Space.xxl,
      alignment: Alignment.center,
      decoration: BoxDecoration(color: Theme.of(context).colorScheme.surfaceContainerHigh, borderRadius: BorderRadius.circular(Radii.sm)),
      child: Text('$index', style: Theme.of(context).textTheme.titleMedium),
    );
  }
}
