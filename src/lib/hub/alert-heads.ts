// Moved here unchanged from hub.ts (board #211: hub.ts is over 2000 lines and makes room so nothing
// in it is folded to hold its count).

/** The heads of the server's alert lines (Rust `rooms::news_kind`):
 * `unconfirmed <name> — no confirmation was seen for …` (`delivery::unconfirmed_line`, the same
 * name class as `mentionTokens`, board #437) and `tmux server lost at ` (`restore_loss::HEAD`,
 * one ring per same-boot loss, board #211); never a line that merely mentions the words. */
export function unconfirmedReport(line: string): boolean {
  return /^(unconfirmed [\p{Alphabetic}\p{N}_-]+ — no confirmation was seen for |tmux server lost at )/u.test(line);
}
