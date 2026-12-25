// 手機安裝：Android 可叫出系統安裝；iPhone 只能引導「分享 → 加入主畫面」。
(() => {
  const isIos = /iPhone|iPad|iPod/.test(navigator.userAgent) || (navigator.platform === 'MacIntel' && navigator.maxTouchPoints > 1);
  const isAndroid = /Android/i.test(navigator.userAgent);
  const isIosSafari = isIos && /Safari/i.test(navigator.userAgent) && !/CriOS|FxiOS|EdgiOS|OPiOS/i.test(navigator.userAgent);
  const standalone = () => window.matchMedia('(display-mode: standalone)').matches || navigator.standalone === true;

  let deferred = null;
  window.addEventListener('beforeinstallprompt', (e) => {
    e.preventDefault();
    deferred = e;
  });
  window.addEventListener('appinstalled', () => {
    deferred = null;
  });

  window.kitchenInstall = {
    platform() {
      if (standalone()) return 'installed';
      if (isIos) return isIosSafari ? 'ios' : 'ios-other';
      if (isAndroid) return 'android';
      return 'other';
    },
    canPrompt() {
      return deferred != null;
    },
    async prompt() {
      if (!deferred) return 'unavailable';
      deferred.prompt();
      const choice = await deferred.userChoice;
      deferred = null;
      return choice.outcome;
    },
  };
})();
