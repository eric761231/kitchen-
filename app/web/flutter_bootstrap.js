{{flutter_js}}
{{flutter_build_config}}

// 不傳 serviceWorkerSettings：Flutter 內建的 Service Worker 會佔用同一個範圍，
// 並在啟動時把自己（連同推播訂閱）註銷。推播用的 push-sw.js 由 push.js 註冊。
_flutter.loader.load();
