// 推播用的 Service Worker：顯示通知，點擊後開到對應聊天室。不做快取。

self.addEventListener('install', () => self.skipWaiting());
self.addEventListener('activate', (e) => e.waitUntil(self.clients.claim()));

self.addEventListener('push', (event) => {
  let data = {};
  try {
    data = event.data ? event.data.json() : {};
  } catch (_) {
    // 內容無法解析也一定要顯示通知，否則 iOS 會取消這台裝置的訂閱
  }
  event.waitUntil(
    self.registration.showNotification(data.title || '辦公室廚房', {
      body: data.body || '有新訊息',
      icon: 'icons/Icon-192.png',
      tag: data.room_id, // 同一聊天室只保留最新一則，不洗版
      renotify: Boolean(data.room_id),
      data: { room_id: data.room_id },
    }),
  );
});

self.addEventListener('notificationclick', (event) => {
  event.notification.close();
  const room = event.notification.data && event.notification.data.room_id;
  event.waitUntil(
    (async () => {
      const windows = await self.clients.matchAll({ type: 'window', includeUncontrolled: true });
      if (windows.length > 0) {
        const win = windows[0];
        win.postMessage({ type: 'open-room', room_id: room });
        return win.focus();
      }
      const url = new URL(self.registration.scope);
      if (room) url.searchParams.set('room', room);
      return self.clients.openWindow(url.href);
    })(),
  );
});
