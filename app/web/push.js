// 瀏覽器 Web Push 的薄包裝，由 lib/push/push_web.dart 呼叫。
(() => {
  const supported = 'serviceWorker' in navigator && 'PushManager' in window && 'Notification' in window;
  const isIos = /iPhone|iPad|iPod/.test(navigator.userAgent) || (navigator.platform === 'MacIntel' && navigator.maxTouchPoints > 1);
  const standalone = window.matchMedia('(display-mode: standalone)').matches || navigator.standalone === true;

  let registering;
  const registration = () => {
    registering ??= navigator.serviceWorker.register('push-sw.js').then(() => navigator.serviceWorker.ready);
    registering.catch(() => { registering = undefined; });
    return registering;
  };

  const toBytes = (b64url) => {
    const b64 = b64url.replace(/-/g, '+').replace(/_/g, '/');
    return Uint8Array.from(atob(b64.padEnd(Math.ceil(b64.length / 4) * 4, '=')), (c) => c.charCodeAt(0));
  };
  const sameKey = (sub, key) => {
    const current = new Uint8Array(sub.options.applicationServerKey || new ArrayBuffer(0));
    return current.length === key.length && current.every((b, i) => b === key[i]);
  };
  const serialize = (sub) => {
    const j = sub.toJSON();
    return JSON.stringify({ endpoint: j.endpoint, p256dh: j.keys.p256dh, auth: j.keys.auth });
  };

  // 通知被點擊：App 已開著時由 Service Worker 傳訊息，沒開時從網址參數取得。
  let pendingRoom = null;
  let onOpenRoom = null;
  const openRoom = (id) => {
    if (!id) return;
    if (onOpenRoom) onOpenRoom(id);
    else pendingRoom = id;
  };
  const url = new URL(location.href);
  if (url.searchParams.has('room')) {
    openRoom(url.searchParams.get('room'));
    url.searchParams.delete('room');
    history.replaceState(history.state, '', url);
  }
  if ('serviceWorker' in navigator) {
    navigator.serviceWorker.addEventListener('message', (e) => {
      if (e.data && e.data.type === 'open-room') openRoom(e.data.room_id);
    });
    navigator.serviceWorker.startMessages();
  }

  window.kitchenPush = {
    permission() {
      if (supported) return Notification.permission; // default / granted / denied
      return isIos && !standalone ? 'needs-install' : 'unsupported';
    },
    // 必須直接在點擊事件中呼叫：iOS 只在使用者操作當下允許詢問
    requestPermission: () => Notification.requestPermission(),
    // 只在已經訂閱過時回傳訂閱，否則回傳空字串
    async current() {
      const sub = await (await registration()).pushManager.getSubscription();
      return sub ? serialize(sub) : '';
    },
    async subscribe(publicKey) {
      const key = toBytes(publicKey);
      const manager = (await registration()).pushManager;
      let sub = await manager.getSubscription();
      if (sub && !sameKey(sub, key)) {
        await sub.unsubscribe(); // 伺服器金鑰換過，舊訂閱已無法使用
        sub = null;
      }
      sub ??= await manager.subscribe({ userVisibleOnly: true, applicationServerKey: key });
      return serialize(sub);
    },
    async unsubscribe() {
      const sub = await (await registration()).pushManager.getSubscription();
      if (sub) await sub.unsubscribe();
    },
    // 進入聊天室後，清掉通知列上該聊天室的通知
    async clear(roomId) {
      if (!supported || Notification.permission !== 'granted') return;
      for (const n of await (await registration()).getNotifications({ tag: roomId })) n.close();
    },
    listen(callback) {
      onOpenRoom = callback;
      const id = pendingRoom;
      pendingRoom = null;
      if (id) callback(id);
    },
  };
})();
