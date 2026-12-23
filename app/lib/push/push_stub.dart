String pushPermission() => 'unsupported';
Future<String> requestPushPermission() async => 'unsupported';
Future<String> currentSubscription() async => '';
Future<String> subscribePush(String publicKey) async => throw UnsupportedError('push');
Future<void> unsubscribePush() async {}
Future<void> clearNotifications(String roomId) async {}
void listenOpenRoom(void Function(String roomId) onOpen) {}
