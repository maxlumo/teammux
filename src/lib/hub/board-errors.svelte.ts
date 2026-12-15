// Board #307 (rulings 307-1 and 307-2 with notes 5, 16, 18, 21): the page's ONE error line, from three kinds of error,
// each cleared only by its own edge. The ACT's (a person's save, create, reassign, blocks edit, note, open or
// earlier-notes press): its failure writes unless the error of a LATER-started act stands; the start of the next act and
// every exit clear it.
// The DETAIL READ's (the page's automatic refetch, and a successful open's fresh read): its own next success and every
// exit clear it. The LIST's: only its own next success clears it. The line shows the first that stands, in that order.
export function createErrorLine() {
  let act = $state(''), read = $state(''), list = $state('');
  let latest = 0, actAt = 0; // the latest place taken; the place of the act whose error stands
  return {
    get shown() { return act || read || list; },
    /** A person's act starts: it takes the latest place, and the previous act's error goes. */
    start() { act = ''; return ++latest; },
    /** An act's failure: written unless the error of a later-started act stands (note 24): an older act's failure
     * after a later one failed is dropped; after a later one SUCCEEDED the line is free and it is said. */
    actFailed(seq: number, message: string) { if (!act || actAt <= seq) { act = message; actAt = seq; } },
    /** The detail's automatic read answered: '' on success, its error on failure. */
    read(message = '') { read = message; },
    /** The list's read answered: '' on success, its error on failure. */
    list(message = '') { list = message; },
    /** Leaving the detail or the form: the act's and the detail read's go; the list's stays. */
    left() { act = ''; read = ''; },
    /** Another project: all three go. */
    cleared() { act = ''; read = ''; list = ''; },
  };
}
