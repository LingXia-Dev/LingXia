/** What a control or a picture is called, made of what someone wrote. */
import { jinshuText } from '../i18n/text';
import { headOfBytes } from './wholeText';

/** A page may not hold a longer name than 1,024 bytes. */
const MOST = 1_000;

/** `text` as a name, cut with an ellipsis where it is too long; '' when it has nothing to say. */
export function nameOf(text: string, most = MOST): string {
  // Nor a broken character, which a file or an agent can hold.
  const said = /[\0\ud800-\udfff]/.test(text) ? text.replace(/\0/g, '').replace(/[\ud800-\udfff]/gu, '\ufffd') : text;
  return said.trim() === '' ? '' : headOfBytes(said, most);
}

/** The word `key` as a name; what was written shares the room its own words leave. */
export function nameWith(key: `@jinshu.${string}`, args: Readonly<Record<string, unknown>>): string {
  const written = Object.values(args).filter(value => typeof value === 'string').length;
  const most = Math.floor((MOST - 200) / Math.max(1, written));
  return nameOf(jinshuText(key, Object.fromEntries(Object.entries(args).map(([name, value]) => [name, typeof value === 'string' ? nameOf(value, most) : value]))));
}

/** Whether a name made of `text` leaves some of it out. */
export const isCut = (text: string): boolean => text.length * 3 > MOST && nameOf(text) !== text;
