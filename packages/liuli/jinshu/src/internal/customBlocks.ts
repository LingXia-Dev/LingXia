/** Renderers and menu options for custom blocks. */
import { walkBlocks } from '../schema/helpers';
import { indexOf } from '../schema/holdings';
import type { JinshuDocument, JinshuRegistry } from '../schema/types';
import type { CustomBlockView, CustomBlockInsert, CustomBlocks } from '../renderers';
import { iconNames, type FilledIconName, type IconRef } from '@liulidesign/core/Icon';
import { ROOM } from './cost';

export type PageBlocks =
  | {
      /** The registry of block and inline definitions returned by `createRegistry`. With `docKey`, pass it to the source. */
      readonly registry: JinshuRegistry;
    }
  | { readonly registry?: never; readonly customBlocks?: never; readonly customInlines?: never };

export function pageRegistry({ docKey, registry, customBlocks }: { docKey?: string; registry?: JinshuRegistry; customBlocks?: CustomBlocks }) {
  if (docKey !== undefined) {
    if (registry) tellOnce('docKey', 'registry', '`registry` does nothing with a `docKey`: give it to `createJinshuSources`.');
    return;
  }
  for (const type of Object.keys(customBlocks ?? {})) {
    if (!registry?.blocks.has(type)) tellOnce(type, 'registry', `Define "${type}" in the page's registry so its fallback text follows edits.`);
  }
  return registry;
}

/** Only the source's answer can establish that a block needs its fallback. */
export function checkSourceBlocks(blocks: CustomBlocks | undefined, doc: JinshuDocument, unreadable?: readonly string[]): void {
  if (!blocks || !unreadable?.length) return;
  const hidden = new Set(unreadable);
  const tops = new Set(unreadable.map(id => indexOf(doc).blockOf(id)));
  for (const top of tops) if (top) walkBlocks([top], block => {
    if (!hidden.has(block.id) || !customBlockOf(blocks, block.type)) return;
    tellOnce(block.type, 'source', `"${block.type}" shows its fallback. Check the source's registry. It may not define this type, or it may define an older version than the document holds. If the definition is current, check its upgrade.`);
  });
}

export function customBlockOf(blocks: CustomBlocks | undefined, type: string): CustomBlockView | undefined {
  const entry = blocks?.[type];
  const own = typeof entry === 'function' ? { renderBlock: entry } : entry;
  return typeof own?.renderBlock === 'function' ? own : undefined;
}

// The page runtime has a console; the types leave out the DOM's.
declare const console: { error(message: string): void };
export const tellDeveloper = (message: string): void => console.error(`Jinshu: ${message}`);
const told = new Set<string>();
export function tellOnce(type: string, field: string, message: string): void {
  const key = `${type} ${field}`;
  if (told.has(key)) return;
  told.add(key);
  tellDeveloper(message);
}

const shown = (value: unknown): string => (typeof value === 'object' && value !== null ? (Array.isArray(value) ? 'an array' : 'an object') : typeof value === 'function' ? 'a function' : `\`${String(value)}\``);
const isPlain = (value: unknown): boolean => typeof value === 'object' && value !== null && !Array.isArray(value);

const FILLED: Readonly<Record<FilledIconName, true>> = {
  'heart-filled': true, 'star-filled': true, 'bookmark-filled': true, 'folder-filled': true, 'message-filled': true, 'cloud-filled': true, 'notifications-filled': true, 'shield-filled': true,
};
const known = new Set<unknown>([...iconNames, ...Object.keys(FILLED)]);

/** The menu icon for a custom block. Missing or unknown icons use `template`. */
export function customIcon(type: string, icon: unknown): IconRef {
  if (icon === undefined) return 'template';
  if (known.has(icon) || (isPlain(icon) && Array.isArray((icon as { paths?: unknown }).paths))) return icon as IconRef;
  tellOnce(type, 'icon', `\`insert.icon\` of "${type}" is the name of an icon or a set of icon paths; it was ${shown(icon)}, so \`template\` is drawn.`);
  return 'template';
}

/** Reports invalid renderer and menu options to the developer. */
function checkEntry(type: string, entry: unknown): void {
  if (typeof entry === 'function') return;
  const { renderBlock, insert } = (isPlain(entry) ? entry : {}) as { readonly renderBlock?: unknown; readonly insert?: unknown };
  if (typeof renderBlock !== 'function') {
    const others = isPlain(entry) ? Object.keys(entry as object) : [];
    tellOnce(type, 'renderBlock', `"${type}" in \`customBlocks\` is a function that draws the block, or has one as \`renderBlock\`; ${others.length > 0 ? `it has ${others.map(key => `\`${key}\``).join(', ')}` : `it was ${shown(entry)}`}, so the block shows its fallback text and is in no menu.`);
  } else if (insert !== undefined && !isPlain(insert)) {
    tellOnce(type, 'insert', `\`insert\` of "${type}" is an object with a \`label\`; it was ${shown(insert)}, so the block is in no menu.`);
  } else if (insert !== undefined) {
    const { attributes } = insert as { readonly attributes?: unknown };
    if (attributes !== undefined && !isPlain(attributes)) tellOnce(type, 'attributes', `\`insert.attributes\` of "${type}" is what a new block starts with, an object; it was ${shown(attributes)}, so the block is in no menu.`);
  }
}

/** Menu options for a custom block, if present and valid. */
export function customInsertOf(blocks: CustomBlocks | undefined, type: string): CustomBlockInsert | undefined {
  const insert: unknown = customBlockOf(blocks, type)?.insert;
  if (!isPlain(insert)) return undefined;
  const { attributes } = insert as { readonly attributes?: unknown };
  return attributes === undefined || isPlain(attributes) ? (insert as CustomBlockInsert) : undefined;
}

/** Node limits for custom blocks, capped at the page budget. */
export function customNodesOf(blocks: CustomBlocks | undefined): ReadonlyMap<string, number> | undefined {
  const nodes = new Map<string, number>();
  for (const [type, entry] of Object.entries(blocks ?? {})) {
    checkEntry(type, entry);
    const most: unknown = customBlockOf(blocks, type)?.maxNodes;
    if (most === undefined) continue;
    if (typeof most === 'number' && most >= 1) nodes.set(type, Math.min(ROOM, Math.ceil(most)));
    else tellOnce(type, 'maxNodes', `\`maxNodes\` of "${type}" is the most nodes the block draws, a number from 1; it was ${String(most)}.`);
  }
  return nodes.size > 0 ? nodes : undefined;
}
