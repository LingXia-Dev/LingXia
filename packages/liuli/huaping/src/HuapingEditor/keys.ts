import { keyCaps } from '@lingxia/view';
import type { Tool } from '../edit/act';
import type { OrderMove } from '../edit/edit';

/** A tool's letter, beside its digit. */
export const LETTERS: Readonly<Record<string, Tool>> = { v: 'select', h: 'hand', r: 'rectangle', d: 'diamond', o: 'ellipse', a: 'arrow', l: 'line', p: 'pen', t: 'text', n: 'stickynote', f: 'frame', e: 'eraser', k: 'laser' };
export const letterOf = (tool: Tool) => Object.keys(LETTERS).find(letter => LETTERS[letter] === tool)?.toUpperCase();

/** What moves a shape over and under the others. */
export const ORDERS: Readonly<Record<string, OrderMove>> = { ']': 'forward', '[': 'backward', '}': 'front', '{': 'back' };

const SIGNS: Readonly<Record<string, string>> = { Backspace: '⌫', Enter: '↵', Escape: 'Esc', ArrowUp: '↑', ArrowDown: '↓', ArrowLeft: '←', ArrowRight: '→' };

/** A shortcut as this platform writes it: `Mod+Shift+Z`. */
export function caps(chord: string): readonly string[] {
  if (chord === '+') return ['+'];
  return chord.split('+').map(key => (key === 'Mod' ? keyCaps('Mod+G').keys[0] : key === 'Shift' ? keyCaps('Mod+Shift+G').keys[1] : key === 'Alt' ? keyCaps('Alt+ArrowUp').keys[0] : SIGNS[key] ?? key));
}
