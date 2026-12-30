// The render helpers of Liuli core's test harness, bound to this package.
import { fileURLToPath } from 'node:url';
import { harnessFor } from '../../../core/src/testing/harness.mjs';

export const { renderPage, renderExample, described } = harnessFor(fileURLToPath(new URL('../..', import.meta.url)));

export const zh = { env: { language: 'zh-CN' } };

/** The button that opens the text of block `id` for editing. */
export function openerOf(screen, id) {
  const shown = screen.queryAll(n => String(n.props.elementId ?? n.props.id ?? '').endsWith(`-b-${id}`))[0];
  for (let at = shown?.parent; at; at = at.parent) {
    const button = (at.children ?? []).find(child => child.tag === 'button');
    if (button) return button;
  }
  throw new Error(`no closed text block "${id}"`);
}
