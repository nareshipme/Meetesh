/**
 * A cleaner way to read a transcript: leave out "um", "uh", "hmm", a word said twice in a row and a half-said word
 * ("w- we"). Only what is shown changes; the stored transcript, search, notes and exports keep the words as spoken.
 */
const FILLER = /\b(?:u+h+m*|u+m+h*|e+r+m+|e+h+m+|h+m+|m+h*m+|uh-huh|mm-hm+)\b[,.…]*\s*/gi;

export function cleanFillers(text: string): string {
  let t = text;
  t = t.replace(FILLER, "");
  // a half-said word, then the whole word: "w- we", "the sched- schedule"
  t = t.replace(/\b[A-Za-z]{1,6}-\s+(?=[A-Za-z])/g, "");
  // the same word twice or more in a row: "the the plan", "I I think"
  t = t.replace(/\b([A-Za-z']+)(?:[,]?\s+\1\b)+/gi, "$1");
  // " , " left behind, double spaces, a comma or space at the start
  t = t.replace(/\s+([,.!?])/g, "$1").replace(/^[\s,]+/, "").replace(/\s{2,}/g, " ").trim();
  return t.length > 0 ? t[0].toUpperCase() + t.slice(1) : t;
}
