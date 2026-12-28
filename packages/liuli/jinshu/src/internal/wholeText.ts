/** Text cut without breaking what reads as one character. */

/** The bytes `text` takes as UTF-8. */
export function utf8Bytes(text: string): number {
  let bytes = 0;
  for (let i = 0; i < text.length; i++) {
    const code = text.charCodeAt(i);
    bytes += code < 0x80 ? 1 : code < 0x800 ? 2 : code >= 0xd800 && code < 0xe000 ? 2 : 3;
  }
  return bytes;
}

/** Joined to the character before it: the second half of a pair, an accent, a sign that shapes an emoji. */
const JOINS = /^(?:[\p{M}\u200d\ufe0e\ufe0f\u{1f3fb}-\u{1f3ff}\u{e0020}-\u{e007f}])/u;
/** Accents without end are cut like letters. */
const MOST_JOINED = 24;

const isHalf = (text: string, at: number): boolean => {
  const [before, after] = [text.charCodeAt(at - 1), text.charCodeAt(at)];
  return before >= 0xd800 && before < 0xdc00 && after >= 0xdc00 && after < 0xe000;
};

/** Where to cut `text` instead of `at`: there, or before the character `at` lies in. */
export function wholeAt(text: string, at: number): number {
  if (at <= 0 || at >= text.length) return Math.max(0, Math.min(at, text.length));
  let end = isHalf(text, at) ? at - 1 : at;
  const whole = end;
  while (end > 0 && whole - end < MOST_JOINED && (JOINS.test(text.slice(end, end + 2)) || text[end - 1] === '\u200d')) end -= isHalf(text, end - 1) ? 2 : 1;
  return end > 0 && whole - end < MOST_JOINED ? end : whole;
}

/** `text` when it is `most` long or shorter, else its beginning with an ellipsis. */
export function headOf(text: string, most: number): string {
  return text.length <= most ? text : `${text.slice(0, wholeAt(text, most - 1)).trimEnd()}…`;
}

/** {@link headOf} by the bytes `text` takes as UTF-8. */
export function headOfBytes(text: string, most: number): string {
  if (text.length * 3 <= most || utf8Bytes(text) <= most) return text;
  let [bytes, end] = [3, 0];
  for (const char of text) {
    bytes += utf8Bytes(char);
    if (bytes > most) break;
    end += char.length;
  }
  return `${text.slice(0, wholeAt(text, end)).trimEnd()}…`;
}

/** How much of `was` and `now` is the same at each end, in whole characters. */
export function sharedEnds(was: string, now: string): { readonly head: number; readonly tail: number } {
  const most = Math.min(was.length, now.length);
  let head = 0;
  while (head < most && was[head] === now[head]) head++;
  head = Math.min(wholeAt(was, head), wholeAt(now, head));
  let tail = 0;
  while (tail < most - head && was[was.length - 1 - tail] === now[now.length - 1 - tail]) tail++;
  while (tail > 0 && (wholeAt(was, was.length - tail) !== was.length - tail || wholeAt(now, now.length - tail) !== now.length - tail)) tail--;
  return { head, tail };
}
