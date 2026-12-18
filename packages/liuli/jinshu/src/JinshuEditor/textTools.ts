/** Find and replace: the pure half of the editor's command. */

export interface FindOptions {
  readonly matchCase?: boolean;
  readonly regex?: boolean;
}

/** A search ready to run, or why the typed regular expression is not one. */
export type FindPattern = { readonly ok: true; readonly re: RegExp; readonly regex: boolean } | { readonly ok: false; readonly error: string };

/** `query` as a search; null when it is empty. A bad regular expression answers its error and never throws. */
export function findPattern(query: string, options: FindOptions = {}): FindPattern | null {
  if (!query) return null;
  const source = options.regex ? query : query.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  try {
    return { ok: true, re: new RegExp(source, options.matchCase ? 'gdu' : 'giud'), regex: options.regex === true };
  } catch (err) {
    return { ok: false, error: err instanceof Error ? err.message : String(err) };
  }
}

/** Each non-empty match of `pattern` in `text`, left to right, at most `limit`. */
export function findMatches(text: string, pattern: FindPattern, limit = Infinity): RegExpMatchArray[] {
  const out: RegExpMatchArray[] = [];
  if (!pattern.ok || limit <= 0) return out;
  // An empty match (`^`, `a*`) has nothing to mark or replace.
  for (const m of text.matchAll(pattern.re)) {
    if (m[0] === '') continue;
    out.push(m);
    if (out.length >= limit) break;
  }
  return out;
}

/** The text that replaces `match`: `$1`, `$<name>`, `$&` and `$$` expand for a regular expression; otherwise `template` as typed. */
export function replacementFor(template: string, match: RegExpMatchArray, pattern: FindPattern): string {
  if (!pattern.ok || !pattern.regex) return template;
  const groups = match.length - 1;
  return template.replace(/\$(\$|&|<([^>]*)>|(\d\d?))/g, (all, token: string, name: string | undefined, digits: string | undefined) => {
    if (token === '$') return '$';
    if (token === '&') return match[0];
    if (name !== undefined) return match.groups ? match.groups[name] ?? '' : all;
    let n = Number(digits);
    let rest = '';
    // `$12` with one group is `$1` then "2", as String.replace reads it.
    if (digits!.length === 2 && (n > groups || n === 0)) {
      n = Number(digits![0]);
      rest = digits![1];
    }
    if (n === 0 || n > groups) return all;
    return (match[n] ?? '') + rest;
  });
}
