/// 平台推播介面：網頁版用 Web Push；其他平台（Android APK）目前不支援。
library;

export 'push_stub.dart' if (dart.library.js_interop) 'push_web.dart';
