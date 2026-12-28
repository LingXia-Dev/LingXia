/** Two lists up to this many pairs are compared pair by pair; longer ones by what each holds once. */
const PAIRS = 250_000;

/** The pairs of equal entries, both rising: those at both ends, then the most there are, in long lists nearly so. */
export function equalInOrder(a: readonly string[], b: readonly string[]): [number, number][] {
  const found: [number, number][] = [];
  const between = (aFrom: number, aTo: number, bFrom: number, bTo: number): void => {
    while (aFrom < aTo && bFrom < bTo && a[aFrom] === b[bFrom]) found.push([aFrom++, bFrom++]);
    let same = 0;
    while (aFrom < aTo - same && bFrom < bTo - same && a[aTo - same - 1] === b[bTo - same - 1]) same += 1;
    const [n, m] = [aTo - same - aFrom, bTo - same - bFrom];
    if (n > 0 && m > 0) {
      if (n * m <= PAIRS) {
        const w = m + 1;
        const dp = new Uint16Array((n + 1) * w);
        for (let i = n - 1; i >= 0; i--) {
          for (let j = m - 1; j >= 0; j--) {
            dp[i * w + j] = a[aFrom + i] === b[bFrom + j] ? dp[(i + 1) * w + j + 1] + 1 : Math.max(dp[(i + 1) * w + j], dp[i * w + j + 1]);
          }
        }
        for (let i = 0, j = 0; i < n && j < m; ) {
          if (a[aFrom + i] === b[bFrom + j]) found.push([aFrom + i++, bFrom + j++]);
          else if (dp[(i + 1) * w + j] >= dp[i * w + j + 1]) i++;
          else j++;
        }
      } else {
        const [aEnd, bEnd] = [aFrom + n, bFrom + m];
        const once = rising(onceInBoth(a, aFrom, aEnd, b, bFrom, bEnd));
        for (const [i, j] of once) {
          between(aFrom, i, bFrom, j);
          found.push([i, j]);
          [aFrom, bFrom] = [i + 1, j + 1];
        }
        // With nothing to divide them by, the rest is left to the pairing by type.
        if (once.length > 0) between(aFrom, aEnd, bFrom, bEnd);
      }
    }
    for (let k = same; k > 0; k--) found.push([aTo - k, bTo - k]);
  };
  between(0, a.length, 0, b.length);
  return found;
}

/** Where the entries stand that each stretch holds once, in the order of `a`. */
function onceInBoth(a: readonly string[], aFrom: number, aTo: number, b: readonly string[], bFrom: number, bTo: number): [number, number][] {
  const placesIn = (list: readonly string[], from: number, to: number) => {
    const places = new Map<string, number>();
    for (let i = from; i < to; i++) places.set(list[i], places.has(list[i]) ? -1 : i);
    return places;
  };
  const inB = placesIn(b, bFrom, bTo);
  return [...placesIn(a, aFrom, aTo)].flatMap(([key, i]) => {
    const j = inB.get(key) ?? -1;
    return i >= 0 && j >= 0 ? [[i, j] as [number, number]] : [];
  });
}

/** The longest run of `pairs`, not necessarily adjacent, whose second places rise. */
function rising(pairs: readonly [number, number][]): [number, number][] {
  const ends: number[] = [];
  const before: number[] = [];
  pairs.forEach(([, j], at) => {
    let [low, high] = [0, ends.length];
    while (low < high) {
      const middle = (low + high) >> 1;
      if (pairs[ends[middle]][1] < j) low = middle + 1;
      else high = middle;
    }
    before[at] = low > 0 ? ends[low - 1] : -1;
    ends[low] = at;
  });
  const run: [number, number][] = [];
  for (let at = ends[ends.length - 1] ?? -1; at >= 0; at = before[at]) run.push(pairs[at]);
  return run.reverse();
}
