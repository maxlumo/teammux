// The G1 login probe's words, en and zh (board #239, ruling 239-2): kept here, beside the probe, because
// core/i18n.svelte.ts is over 2000 lines and does not grow; removed with the probe after the gate.
export const g1Words = {
  en: {
    title: 'Login probe (G1)',
    hint: 'A run writes a value, waits 10 s, and the app then closes itself. Keep the app in front until it closes by itself; then open it again, come back here, and copy the results. Three runs.',
    waiting: 'Keep the app in front: it closes by itself in {s} s.',
    aborted: 'The last run did not close the app, so it measured nothing (its line says why). Start another.',
    ending: 'Closing the app now. Open it again and come back here.',
    failed: 'The probe could not run here.',
    run: 'Start a run',
    unrecorded: 'This run could not be recorded as excluded; do not count run {n}.',
    embedded: 'This app runs the gateway itself: ending the app ends the gateway too, and every client of it is disconnected until the app is open again.',
  },
  zh: {
    title: '登录探针（G1）',
    hint: '每次运行写入一个值，等待 10 秒，然后应用会自行关闭。在它自行关闭之前请让应用保持在前台；之后重新打开应用，回到这里，复制结果。运行三次。',
    waiting: '请让应用保持在前台：它将在 {s} 秒后自行关闭。',
    aborted: '上一次运行没有关闭应用，因此没有测到任何结果（原因见其结果行）。请再运行一次。',
    ending: '正在关闭应用。请重新打开并回到这里。',
    failed: '探针无法在这里运行。',
    run: '开始运行',
    unrecorded: '这次运行无法被记录为排除；请不要计入第 {n} 次运行。',
    embedded: '本应用自身运行着网关：结束应用也会结束网关，在应用重新打开之前，所有连接它的客户端都会断开。',
  },
} as const;

/** One of the probe's words in the UI's language (English for any other). */
export function g1Word(lang: string, key: keyof typeof g1Words.en): string {
  return (lang === 'zh' ? g1Words.zh : g1Words.en)[key];
}
