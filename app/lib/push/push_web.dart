/// 對應 web/push.js 的 `window.kitchenPush`。
library;

import 'dart:js_interop';

@JS('kitchenPush')
external _KitchenPush get _push;

extension type _KitchenPush._(JSObject _) implements JSObject {
  external String permission();
  external JSPromise<JSString> requestPermission();
  external JSPromise<JSString> current();
  external JSPromise<JSString> subscribe(String publicKey);
  external JSPromise<JSAny?> unsubscribe();
  external JSPromise<JSAny?> clear(String roomId);
  external void listen(JSFunction callback);
}

String pushPermission() => _push.permission();
Future<String> requestPushPermission() async => (await _push.requestPermission().toDart).toDart;
Future<String> currentSubscription() async => (await _push.current().toDart).toDart;
Future<String> subscribePush(String publicKey) async => (await _push.subscribe(publicKey).toDart).toDart;
Future<void> unsubscribePush() => _push.unsubscribe().toDart;
Future<void> clearNotifications(String roomId) => _push.clear(roomId).toDart;
void listenOpenRoom(void Function(String roomId) onOpen) => _push.listen(((JSString id) => onOpen(id.toDart)).toJS);
