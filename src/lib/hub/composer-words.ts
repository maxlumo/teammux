// The words of the Hub composer's send feedback, en and zh (moved as they were from core/i18n.svelte.ts, board
// #257: that file is over 2000 lines and does not grow); it spreads these tables into its own. The two
// hubPost* lines are a post whose outcome is unknown (#257, send-outcome.ts).
export const composerWords: { en: Record<string, string>; zh: Record<string, string> } = {
  en: {
    hubFilterLockedSend: 'Showing only {name}. To send to {names}, leave that view first.',
    hubFilterUnreachable: 'Showing only {name}, who is stopped and cannot receive. Leave that view to write to anyone else.',
    hubReplyStopped: '{name} is stopped and cannot receive a reply.',
    hubCommandFailed: '{command} failed',
    hubCommandFailedFor: '{command} failed for: {names}',
    hubPostUnconfirmed: 'Not confirmed: send again, it will not be sent twice.',
    hubPostMaybeSent: 'May have been sent: look at the room before sending again.',
    hubCopyDiagnostic: 'Copy diagnostic',
    hubCopyDiagnosticFailed: 'Could not copy: the text is in Settings › About (long-press TeamMux)',
    hubPostDuplicate: 'It was already in the room: nothing was sent again.',
  },
  zh: {
    hubFilterLockedSend: '正在只看 {name}。要发给 {names}，请先退出过滤。',
    hubFilterUnreachable: '正在只看 {name}，它已停止，收不到消息。要发给别人，请先退出过滤。',
    hubReplyStopped: '{name} 已停止，无法回复。',
    hubCommandFailed: '{command} 执行失败',
    hubCommandFailedFor: '{command} 未送达：{names}',
    hubPostUnconfirmed: '未确认送达：可以再发一次，不会重复发送。',
    hubPostMaybeSent: '可能已发出：再次发送前请先看一下房间。',
    hubCopyDiagnostic: '复制诊断',
    hubCopyDiagnosticFailed: '无法复制：文本在 设置 › 关于（长按 TeamMux）',
    hubPostDuplicate: '这条消息已经在房间里了：没有再次发送。',
  },
};
