/** The words of the details that need a person (`PERSON_DETAILS`), moved whole out of
 * i18n.svelte.ts (over 2000 lines, board #220), and of the restore hold that waits for
 * its own evidence (`restore_confirming`, ruling 220-4: not a person's). */
export const personDetailWords: { en: Record<string, string>; zh: Record<string, string> } = {
  en: {
    hubDetail_auth_expired: 'auth expired — run mwinit, then restart it',
    hubDetail_conversation_blocked: 'conversation blocked — save its state, then clear the conversation',
    hubDetail_recovery_exhausted: 'auto-continue stopped — needs a person',
    hubDetail_restore_not_ready: 'restored, not confirmed — release it, or type a prompt into it',
    hubDetail_restore_confirming: 'restored, waiting for its own confirmation',
    hubDetail_provider_failed: 'provider refused it — fix what the error says, then send it a line',
  },
  zh: {
    hubDetail_auth_expired: '凭证过期——运行 mwinit 后重启它',
    hubDetail_conversation_blocked: '对话卡住——保存进度后清空对话',
    hubDetail_recovery_exhausted: '自动继续已停止——需要人处理',
    hubDetail_restore_not_ready: '已恢复，尚未确认——释放它，或在窗口里输入一条消息',
    hubDetail_restore_confirming: '已恢复，正在等待它自己的确认',
    hubDetail_provider_failed: '服务商拒绝了请求——按错误提示处理后再给它发一条消息',
  },
};
