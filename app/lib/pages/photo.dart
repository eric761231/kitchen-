import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../chat/chat_store.dart';
import '../chat/models.dart';
import '../theme.dart';

/// 需登入才能看的照片：載入中先佔位，失敗可點擊重試。
class RemotePhoto extends StatefulWidget {
  const RemotePhoto({super.key, required this.store, required this.path, this.fit = BoxFit.cover});
  final ChatStore store;
  final String path;
  final BoxFit fit;

  @override
  State<RemotePhoto> createState() => _RemotePhotoState();
}

class _RemotePhotoState extends State<RemotePhoto> {
  late Future<Uint8List> _bytes = widget.store.image(widget.path);

  void _retry() => setState(() {
    widget.store.forgetImage(widget.path);
    _bytes = widget.store.image(widget.path);
  });

  @override
  Widget build(BuildContext context) => FutureBuilder(
    future: _bytes,
    builder: (context, snap) {
      if (snap.hasData) return Image.memory(snap.data!, fit: widget.fit, gaplessPlayback: true, semanticLabel: '照片');
      return ColoredBox(
        color: Theme.of(context).colorScheme.surfaceContainerHigh,
        child: Center(
          child: snap.hasError
              ? TextButton.icon(onPressed: _retry, icon: const Icon(Icons.refresh), label: const Text('重新載入'))
              : const CircularProgressIndicator(),
        ),
      );
    },
  );
}

/// 對話中的照片；點擊看大圖。
class PhotoBubble extends StatelessWidget {
  const PhotoBubble({super.key, required this.store, required this.message});
  final ChatStore store;
  final ChatMessage message;

  @override
  Widget build(BuildContext context) {
    final image = message.image;
    final Widget child;
    if (image == null) {
      child = Image.memory(message.upload!, fit: BoxFit.cover, semanticLabel: '傳送中的照片');
    } else {
      child = AspectRatio(
        // 過長的截圖裁切顯示，避免佔滿整個畫面
        aspectRatio: (image.width / image.height).clamp(0.6, 2.0),
        child: Stack(
          fit: StackFit.expand,
          children: [
            RemotePhoto(store: store, path: image.thumbPath),
            Material(
              type: MaterialType.transparency,
              child: Semantics(
                button: true,
                label: '看大圖',
                child: InkWell(
                  onTap: () => Navigator.of(context).push(
                    MaterialPageRoute<void>(
                      fullscreenDialog: true,
                      builder: (_) => PhotoPage(store: store, image: image),
                    ),
                  ),
                ),
              ),
            ),
          ],
        ),
      );
    }
    return ConstrainedBox(
      constraints: const BoxConstraints(maxWidth: kPhotoBubbleWidth, maxHeight: kPhotoBubbleWidth * 1.5),
      child: ClipRRect(borderRadius: BorderRadius.circular(Radii.md), child: child),
    );
  }
}

/// 全螢幕看照片，可雙指縮放。
class PhotoPage extends StatelessWidget {
  const PhotoPage({super.key, required this.store, required this.image});
  final ChatStore store;
  final ChatImage image;

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: AppBar(title: const Text('照片')),
    body: SafeArea(
      child: InteractiveViewer(
        maxScale: 5,
        child: SizedBox.expand(
          child: RemotePhoto(store: store, path: image.path, fit: BoxFit.contain),
        ),
      ),
    ),
  );
}
