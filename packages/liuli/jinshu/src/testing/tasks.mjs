import { createRegistry, list, listItem } from '../schema/internal.ts';

export const badge = {
  type: 'x-app-badge', version: 2, content: 'none', aiDescription: 'A name tag',
  upgrade: ({ label, color }) => ({ name: label, color, size: 'small' }),
  attributesSchema: {
    type: 'object', required: ['name', 'color', 'size'], additionalProperties: false,
    properties: { name: { type: 'string' }, color: { type: 'string' }, size: { type: 'string' }, note: { type: 'string' } },
  },
  fallbackText: ({ name, note }) => [name, note].filter(Boolean).join(' '),
};
export const registry = createRegistry({ blocks: [badge] });
export const oldBadge = (label = 'June', color = 'blue') => ({ id: 'g', type: badge.type, version: 1, attributes: { label, color }, fallback: label });
export const tasks = () => list('task', [listItem('Done', { id: 'done', checked: true }), listItem('Later', { id: 'later' })], { id: 'tasks' });
export const moveTasks = (pick, id = 'tasks', list = 'l', item = 'i1') => ({ op: 'move', id, to: pick([{ start: list }, { end: list }, { before: item }, { after: item }]) });

/** Each checked item still has its box, even if the list was split. */
export function keepsTicks(before, after) {
  const checked = doc => doc.blocks.flatMap(b => b.style === 'task' ? b.items.filter(i => i.checked).map(i => i.id) : []);
  const kept = new Set(checked(after));
  return checked(before).every(id => kept.has(id));
}
