const DIGITS = '0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz';
const LAST = DIGITS[DIGITS.length - 1];

// A key is a whole part, whose first letter gives its length ("a" one digit, "b" two, "Z" one below
// zero…), and a fraction, so keys compare as plain strings.
function wholeLength(head: string): number {
  if (head >= 'a' && head <= 'z') return head.charCodeAt(0) - 97 + 2;
  if (head >= 'A' && head <= 'Z') return 90 - head.charCodeAt(0) + 2;
  return 0;
}

const SMALLEST = `A${'0'.repeat(26)}`;

export function isOrderKey(key: unknown): key is string {
  if (typeof key !== 'string' || !/^[A-Za-z][0-9A-Za-z]*$/.test(key) || key === SMALLEST) return false;
  const length = wholeLength(key[0]);
  return key.length >= length && !(key.length > length && key.endsWith('0'));
}

const wholeOf = (key: string) => key.slice(0, wholeLength(key[0]));

function step(whole: string, by: 1 | -1): string | null {
  const [head, ...digits] = whole;
  const [from, to] = by === 1 ? [LAST, '0'] : ['0', LAST];
  for (let i = digits.length - 1; i >= 0; i--) {
    if (digits[i] !== from) {
      digits[i] = DIGITS[DIGITS.indexOf(digits[i]) + by];
      return head + digits.join('');
    }
    digits[i] = to;
  }
  if (by === 1) {
    if (head === 'Z') return 'a0';
    if (head === 'z') return null;
    const next = String.fromCharCode(head.charCodeAt(0) + 1);
    return next + (next > 'a' ? digits.join('') + to : digits.slice(1).join(''));
  }
  if (head === 'a') return `Z${LAST}`;
  if (head === 'A') return null;
  const next = String.fromCharCode(head.charCodeAt(0) - 1);
  return next + (next < 'Z' ? digits.join('') + to : digits.slice(1).join(''));
}

function middle(a: string, b: string | null): string {
  if (b !== null) {
    let same = 0;
    while ((a[same] ?? '0') === b[same]) same++;
    if (same > 0) return b.slice(0, same) + middle(a.slice(same), b.slice(same));
  }
  const low = a ? DIGITS.indexOf(a[0]) : 0;
  const high = b !== null ? DIGITS.indexOf(b[0]) : DIGITS.length;
  if (high - low > 1) return DIGITS[Math.round(0.5 * (low + high))];
  if (b !== null && b.length > 1) return b[0];
  return DIGITS[low] + middle(a.slice(1), null);
}

/** A key that sorts between two others; null is before all or after all. */
export function keyBetween(a: string | null, b: string | null): string {
  if (a === null) {
    if (b === null) return 'a0';
    const whole = wholeOf(b);
    if (whole === SMALLEST) return whole + middle('', b.slice(whole.length));
    if (whole < b) return whole;
    const under = step(whole, -1)!;
    return under === SMALLEST ? under + middle('', null) : under;
  }
  const whole = wholeOf(a);
  const rest = a.slice(whole.length);
  if (b === null) return step(whole, 1) ?? whole + middle(rest, null);
  if (whole === wholeOf(b)) return whole + middle(rest, b.slice(whole.length));
  const next = step(whole, 1);
  return next !== null && next < b ? next : whole + middle(rest, null);
}

function between(a: string | null, b: string | null, count: number): string[] {
  if (count === 0) return [];
  if (b === null) {
    const keys = [keyBetween(a, null)];
    while (keys.length < count) keys.push(keyBetween(keys[keys.length - 1], null));
    return keys;
  }
  if (count === 1) return [keyBetween(a, b)];
  const half = Math.floor(count / 2);
  const key = keyBetween(a, b);
  return [...between(a, key, half), key, ...between(key, b, count - half - 1)];
}

/** Which keys to keep so that the rest are as few as possible: the longest run that already goes up. */
function rising(keys: readonly (string | null)[]): Set<number> {
  const ends: number[] = [];
  const before: number[] = [];
  keys.forEach((key, i) => {
    if (key === null) return;
    let [low, high] = [0, ends.length];
    while (low < high) {
      const at = (low + high) >> 1;
      if (keys[ends[at]]! < key) low = at + 1;
      else high = at;
    }
    before[i] = low > 0 ? ends[low - 1] : -1;
    ends[low] = i;
  });
  const kept = new Set<number>();
  for (let i = ends.length ? ends[ends.length - 1] : -1; i >= 0; i = before[i]) kept.add(i);
  return kept;
}

/** The same elements with `index` keys that sort as the array does; ones that already do keep theirs. */
export function withOrder<T extends { readonly index: string | null }>(elements: readonly T[]): readonly T[] {
  const kept = rising(elements.map(({ index }) => (isOrderKey(index) ? index : null)));
  if (kept.size === elements.length) return elements;
  const next = [...elements];
  for (let i = 0; i < next.length; ) {
    if (kept.has(i)) {
      i++;
      continue;
    }
    let end = i;
    while (end < next.length && !kept.has(end)) end++;
    rekey(next, i, end);
    i = end;
  }
  return next;
}

/** Gives those from `start` up to `end` keys between the two around them. */
function rekey<T extends { readonly index: string | null }>(elements: T[], start: number, end: number): void {
  const keys = between(start > 0 ? elements[start - 1].index : null, end < elements.length ? elements[end].index : null, end - start);
  keys.forEach((index, at) => (elements[start + at] = { ...elements[start + at], index }));
}

const isRight = (elements: readonly { readonly index: string | null }[], at: number) => at === elements.length || (isOrderKey(elements[at].index) && (at === 0 || elements[at - 1].index! < elements[at].index!));
/** Whether the keys sort as the array does. */
export const isInOrder = (elements: readonly { readonly index: string | null }[]) => elements.every((_, at) => isRight(elements, at));

/** Puts the keys of elements in order that came to these `places`, where all others are in order. */
export function orderAt<T extends { readonly index: string | null }>(elements: T[], places: readonly number[]): void {
  const sorted = [...places].sort((a, b) => a - b);
  for (let i = 0; i < sorted.length; ) {
    let end = i + 1;
    while (end < sorted.length && sorted[end] === sorted[end - 1] + 1) end++;
    const [first, last] = [sorted[i], sorted[end - 1] + 1];
    let at = first;
    while (at <= last && isRight(elements, at)) at++;
    if (at <= last) rekey(elements, first, last);
    i = end;
  }
}
