const WS_RE = /[\t\n\f\r\p{Zs}]/u;
const isWs = (c: string) => WS_RE.test(c);

function charBefore(s: string, i: number): string | undefined {
  if (i <= 0) return undefined;
  const last = s.slice(Math.max(0, i - 2), i);
  const cp = last.codePointAt(last.length - 1);
  return cp !== undefined && cp >= 0xdc00 && cp <= 0xdfff && last.length === 2 ? last : last[last.length - 1];
}

const EXT_URL_RE = /(?:https?:\/\/|www\.)[A-Za-z0-9_-]+(?:\.[A-Za-z0-9_-]+)*[^\s<]*/iy;
const EXT_EMAIL_RE = /[A-Za-z0-9._+-]+@[A-Za-z0-9_-]+(?:\.[A-Za-z0-9_-]+)+/y;
const EMAIL_CHAR_RE = /[A-Za-z0-9._+-]/;
const ALNUM_RE = /[A-Za-z0-9]/;

/**
 * A bare address at `pos`, as GFM's extended autolinks: `https://…`, `www.…` and e-mail addresses, without
 * trailing punctuation or an unmatched closing parenthesis. Null when none starts there.
 */
export function scanBareLink(s: string, pos: number): { text: string; href: string } | null {
  const c = s[pos];
  if (c === undefined || !EMAIL_CHAR_RE.test(c)) return null;
  const prev = charBefore(s, pos);
  if ((c === 'h' || c === 'H' || c === 'w' || c === 'W') && (prev === undefined || isWs(prev) || '*_~('.includes(prev))) {
    EXT_URL_RE.lastIndex = pos;
    const m = EXT_URL_RE.exec(s);
    if (m) {
      const found = m[0];
      let opened = 0;
      let closed = 0;
      for (const ch of found) { if (ch === '(') opened += 1; else if (ch === ')') closed += 1; }
      // Trim by index with running counts: re-counting or re-slicing per step is quadratic in a run of `)`.
      let end = found.length;
      for (;;) {
        const ch = found[end - 1];
        if (`?!.,:*_~'"`.includes(ch)) end -= 1;
        else if (ch === ')' && closed > opened) { end -= 1; closed -= 1; }
        else if (ch === ';') {
          let amp = end - 2;
          while (amp >= 0 && ALNUM_RE.test(found[amp])) amp -= 1;
          if (amp < 0 || found[amp] !== '&' || amp === end - 2) break;
          end = amp;
        } else break;
      }
      const text = found.slice(0, end);
      const domain = /^(?:https?:\/\/|www\.)([A-Za-z0-9_.-]+)/i.exec(text)?.[1] ?? '';
      const segs = domain.split('.');
      if (segs.length >= 2 && !segs.slice(-2).some(seg => seg.includes('_')) && segs.every(Boolean)) {
        return { text, href: /^www\./i.test(text) ? `http://${text}` : text };
      }
    }
  }
  if (EMAIL_CHAR_RE.test(c) && (prev === undefined || !EMAIL_CHAR_RE.test(prev))) {
    EXT_EMAIL_RE.lastIndex = pos;
    const m = EXT_EMAIL_RE.exec(s);
    if (m) {
      let text = m[0];
      while (text.endsWith('.')) text = text.slice(0, -1);
      if (!/[-_]$/.test(text) && text.includes('.', text.indexOf('@'))) return { text, href: `mailto:${text}` };
    }
  }
  return null;
}
