/// 對應 web/install.js 的 `window.kitchenInstall`。
library;

import 'dart:js_interop';

@JS('kitchenInstall')
external _KitchenInstall get _install;

extension type _KitchenInstall._(JSObject _) implements JSObject {
  external String platform();
  external bool canPrompt();
  external JSPromise<JSString> prompt();
}

String installPlatform() => _install.platform();
bool canPromptInstall() => _install.canPrompt();
Future<String> promptInstall() async => (await _install.prompt().toDart).toDart;
