// The PWA install offer's words, en and zh (moved here unchanged from core/i18n.svelte.ts, board #211:
// that file is over 2000 lines and makes room so nothing in it is folded to hold its count).
export const installWords: { en: Record<string, string>; zh: Record<string, string> } = {
  en: {
    installTitle: 'Install TeamMux',
    installDesc: 'Add it to your home screen for a fullscreen, app-like experience.',
    installBtn: 'Install',
    installLater: 'Not now',
    installIosHint: 'Tap the Share button, then “Add to Home Screen”.',
  },
  zh: {
    installTitle: '安装 TeamMux',
    installDesc: '添加到主屏幕，获得全屏的原生 App 体验。',
    installBtn: '安装',
    installLater: '以后再说',
    installIosHint: '点击分享按钮，然后选择"添加到主屏幕"。',
  },
};
