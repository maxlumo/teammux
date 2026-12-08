// The words of a same-boot tmux server loss on the app shell's one bar (board #211), en and zh.
// They live beside the banner because core/i18n.svelte.ts is over 2000 lines (board #203,
// ruling 203-1); it spreads these tables into its own.
export const serverLossWords: { en: Record<string, string>; zh: Record<string, string> } = {
  en: {
    lossTitle: 'The tmux server was lost at {time} (this boot)',
    lossNote: 'Nothing was restarted. Restore brings back: {projects}.',
    lossRestore: 'Restore',
    lossDismiss: 'Dismiss',
    lossConfirmTitle: 'Restore these projects?',
    lossConfirmNote: 'Restore starts their windows and agents again: {projects}.',
    lossFailed: 'The restore could not start: {reason}',
  },
  zh: {
    lossTitle: 'tmux 服务器在 {time} 丢失（本次开机）',
    lossNote: '没有自动重启。恢复会带回：{projects}。',
    lossRestore: '恢复',
    lossDismiss: '忽略',
    lossConfirmTitle: '恢复这些项目？',
    lossConfirmNote: '恢复会重新启动它们的窗口和智能体：{projects}。',
    lossFailed: '无法开始恢复：{reason}',
  },
};
