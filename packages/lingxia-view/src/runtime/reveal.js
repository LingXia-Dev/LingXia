// `reveal(id)`: a handler asks for the element with that `id` to be scrolled into view. The host
// takes the requests after the render the handler caused and moves the scrolls around the element.
import { outsideRender } from './state.js';
import { mark, unmark, REVEALS } from './host-words.js';

let pending = [];
const MOST = 16;

export function reveal(id, options) {
  outsideRender('reveal');
  if (typeof id !== 'string' || !id.length || id.length > 256) throw Error('VIEW_ID: reveal takes an element id of 1..256 characters');
  const block = options?.block ?? 'nearest';
  if (block !== 'nearest' && block !== 'start') throw Error("VIEW_PROP: reveal options.block must be 'nearest' or 'start'");
  if (pending.length < MOST) { pending.push(block === 'start' ? { id, block: 'start' } : id); mark(REVEALS); }
}

export function takeReveals() { const out = pending; pending = []; unmark(REVEALS); return JSON.stringify(out); }

export function resetReveals() { pending = []; }
