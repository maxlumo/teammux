/** The Board thread's words: its agreement lines (#44), moved whole out of i18n.svelte.ts (over 2000 lines) when the
 * thread's earlier-notes control (#269 row 2) joined them, as dash-words.ts was. */
export const boardThreadWords: { en: Record<string, string>; zh: Record<string, string> } = {
  en: {
    boardAgreementCurrent: 'Current agreement',
    boardAgreementNote: 'note {n}',
    boardAgreement: 'agreement',
    boardAgreementSuperseded: 'agreement, superseded by note {n}',
    boardPostAgreement: 'As the current agreement',
    boardAgreementOldServer: 'This server is older than the app and cannot keep an agreement. Turn this off to post it as a plain note.',
    boardEarlierNotes: 'Load earlier notes',
    boardEarlierLoading: 'Loading earlier notes…',
  },
  zh: {
    boardAgreementCurrent: '当前约定',
    boardAgreementNote: '第 {n} 条',
    boardAgreement: '约定',
    boardAgreementSuperseded: '约定，已被第 {n} 条取代',
    boardPostAgreement: '作为当前约定',
    boardAgreementOldServer: '这台服务器版本较旧，无法保存约定。关闭此开关即可作为普通 note 发布。',
    boardEarlierNotes: '加载更早的备注',
    boardEarlierLoading: '加载更早的备注…',
  },
};
