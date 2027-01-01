import { labelIn } from './near.ts';
import type { Drawing, DrawingElement } from './types.ts';

const oneLine = (text: string) => text.replace(/\s+/g, ' ').trim();

/** Finds the words on each element: its own text, its label or its name. */
export function wordsOf(elements: readonly DrawingElement[]): (element: DrawingElement) => string {
  return element => {
    if (element.type === 'text') return oneLine(element.originalText);
    if (element.type === 'frame' || element.type === 'magicframe') return oneLine(element.name ?? '');
    return oneLine(labelIn({ elements }, element.id)?.originalText ?? '');
  };
}

/** What a drawing says, for search, an outline and a screen reader: all its words, top to bottom. */
export function textOf(drawing: Drawing): string;
/** The words of one element as they were typed: a text's own, the label of a shape or an arrow, a frame's name. Empty when it has none or is not there. */
export function textOf(drawing: Drawing, id: string): string;
export function textOf(drawing: Drawing, ...ids: [] | [string]): string {
  const elements = drawing.elements.filter(element => !element.isDeleted);
  if (ids.length) {
    const [id] = ids;
    if (typeof id !== 'string') throw new TypeError(`textOf: the id is ${String(id)}. For the words of the whole drawing leave it out.`);
    const element = elements.find(each => each.id === id);
    if (!element) return '';
    if (element.type === 'text') return element.originalText;
    return (element.type === 'frame' || element.type === 'magicframe' ? element.name : labelIn({ elements }, id)?.originalText) ?? '';
  }
  const words = wordsOf(elements);
  const said = elements.filter(element => !(element.type === 'text' && element.containerId)).map(element => ({ element, text: words(element) })).filter(({ text }) => text);
  return said.sort((a, b) => a.element.y - b.element.y || a.element.x - b.element.x).map(({ text }) => text).join(' · ');
}
