import { type TextMeter, wrapText } from '../geometry/text.ts';
import { fontOf } from '../schema/defaults.ts';
import type { DrawingElement, Point } from '../schema/types.ts';
import { type Style, newId, newShape, newText } from './create.ts';

const MOST_CELLS = 400;
const PAD = 12;
const NARROWEST = 64;
const WIDEST = 260;
const HEAD = '#e9ecef';

/** The cells of rows copied from a spreadsheet; null for any other words. */
export function tableIn(text: string): string[][] | null {
  const rows = text.replace(/\r\n?/g, '\n').replace(/\n+$/, '').split('\n').map(row => row.split('\t').map(cell => cell.trim()));
  const { length } = rows[0];
  if (rows.length < 2 || length < 2 || rows.length * length > MOST_CELLS || rows.some(row => row.length !== length)) return null;
  return rows;
}

/** A table about a point: one group of boxes with sharp corners, the first row shaded. */
export function tableOf(rows: readonly (readonly string[])[], [x, y]: Point, look: Style, meter: TextMeter): DrawingElement[] {
  const style: Style = { ...look, rounded: false, strokeWidth: 1, strokeStyle: 'solid', fillStyle: 'solid', fontSize: Math.min(look.fontSize, 16) };
  const empty = newText('', { x: 0, y: 0 }, style);
  const { role } = fontOf(empty.fontFamily);
  const measure = (line: string) => meter(line, style.fontSize, role);
  const widths = rows[0].map((_, column) => Math.min(WIDEST, Math.max(NARROWEST, ...rows.map(row => measure(row[column]) + 2 * PAD + 2))));
  const heights = rows.map(row => Math.max(...row.map((cell, column) => wrapText(cell, widths[column] - 2 * PAD, measure).split('\n').length)) * style.fontSize * empty.lineHeight + 2 * PAD);
  const sum = (sizes: readonly number[]) => sizes.reduce((all, size) => all + size, 0);
  const [left, top] = [x - sum(widths) / 2, y - sum(heights) / 2];
  const groupIds = [newId()];
  return rows.flatMap((row, i) =>
    row.flatMap((cell, column) => {
      const box = { x: left + sum(widths.slice(0, column)), y: top + sum(heights.slice(0, i)), width: widths[column], height: heights[i] };
      const shape = { ...newShape('rectangle', box, { ...style, backgroundColor: i ? 'transparent' : HEAD }), groupIds };
      return cell ? [shape, { ...newText(cell, { x: 0, y: 0 }, style, shape), groupIds }] : [shape];
    }),
  );
}
