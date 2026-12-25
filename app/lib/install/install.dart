/// 手機安裝：網頁版讀瀏覽器能力；其他平台不顯示安裝按鈕。
library;

export 'install_stub.dart' if (dart.library.js_interop) 'install_web.dart';
