// `copy()`: the host writes the system clipboard and says whether it is there.
import { limits } from '../generated/contract.js';
import { isPlainObject, utf8Length } from './data.js';
import { bridgeError } from './errors.js';
import { outsideRender } from './state.js';

const pending = new Map();

/** `copy(text)` or `copy({ text, html })` from a handler; settles once the clipboard has it. */
export function copy(content) {
  outsideRender('copy');
  const { text, html } = typeof content === 'string' ? { text: content } : isPlainObject(content) ? content : {};
  if (typeof text !== 'string' || (html !== undefined && typeof html !== 'string')) {
    globalThis.__lingxiaCopyRefused();
    throw Error('VIEW_PROP: copy takes a string or { text, html }');
  }
  // In `onCopy` and `onCut` it stands for the selected text, which then must not go out in its place.
  const refuse = (code, message) => { globalThis.__lingxiaCopyRefused(); return Promise.reject(bridgeError(code, `copy: ${message}`)); };
  if (!text && !html) return refuse('E_INVALID_ARG', 'text and html are both empty');
  for (const [name, value] of [['text', text], ['html', html ?? '']]) {
    const bytes = value.length * 3 > limits.clipboardBytes ? utf8Length(value) : 0;
    if (bytes > limits.clipboardBytes) return refuse('E_QUOTA', `${name} is ${bytes} bytes; the limit is ${limits.clipboardBytes}`);
  }
  const id = html ? globalThis.__lingxiaCopy(text, html) : globalThis.__lingxiaCopy(text);
  return new Promise((resolve, reject) => pending.set(id, { resolve, reject }));
}

/** Native: the clipboard has what `copy()` number `id` asked for, or did not take it. */
export function copied(id, done) {
  const wait = pending.get(id);
  pending.delete(id);
  if (done) wait?.resolve();
  else wait?.reject(bridgeError('E_INTERNAL', 'copy: the system clipboard did not take it'));
}
