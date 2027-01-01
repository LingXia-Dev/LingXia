// Renders Liuli examples in Node through `@lingxia/view/testing/wire`. The pages of a test process are those of
// one throwaway lxapp that links the package into its node_modules, so Liuli compiles as an installed
// dependency would: its token file applies and its files are named by package. Another Liuli
// package imports `harnessFor` from `@liulidesign/core/testing`.
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { render, textOf } from '@lingxia/view/testing/wire';

const core = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
const nameOf = dir => JSON.parse(readFileSync(join(dir, 'package.json'), 'utf8')).name;

/**
 * The render helpers for one Liuli package (its folder). Its throwaway apps link that package and
 * core, since every Liuli package builds on core, and the folders in `others`.
 */
export function harnessFor(packageDir, others = []) {
  const own = resolve(packageDir);
  const links = [...new Set([own, core, ...others.map(dir => resolve(dir))])].map(dir => ({ dir, name: nameOf(dir) }));

  let made;
  function app() {
    if (made) return made;
    made = mkdtempSync(join(tmpdir(), 'liuli-unit-'));
    process.once('exit', () => rmSync(made, { recursive: true, force: true }));
    writeFileSync(join(made, 'lxapp.json'), '{}');
    for (const { dir, name } of links) {
      const linked = join(made, 'node_modules', name);
      mkdirSync(dirname(linked), { recursive: true });
      symlinkSync(dir, linked, 'junction');
    }
    return made;
  }

  /**
   * Renders a page of its own, built once however often it is rendered. `page` is its source, or a function from the
   * linked package's directory to the source; it may import any linked package.
   */
  async function renderPage(page, view = {}, { points = true } = {}) {
    const root = app();
    const source = typeof page === 'function' ? page(join(root, 'node_modules', links[0].name)) : page;
    const file = join(root, `page-${createHash('sha256').update(source).digest('hex').slice(0, 16)}.tsx`);
    if (!existsSync(file)) writeFileSync(file, source);
    // Theme steps read as the built-in pack's points, the numbers these tests state, unless a test reads the steps themselves.
    return render(file, view, { root, points });
  }

  /** Renders `<Example />` from `src/<module>.examples.tsx` inside a page. */
  function renderExample(module, example, view = {}, options = {}) {
    // Examples are not exported, so the page imports the file by its path through the link.
    return renderPage(
      linked => `import { ${example} as Example } from ${JSON.stringify(join(linked, 'src', `${module}.examples`))};\n` +
        'export function render() { return <page><Example /></page>; }\n',
      view,
      options,
    );
  }

  return { renderPage, renderExample, described };
}

export const { renderPage, renderExample } = harnessFor(core);

// What a node says inside another's name or description, as the device reads it: its label (or
// image alternative) in place of its subtree, else its own text, runs included.
const said = node => [node.props.ariaLabel, node.props.imageAlt, node.tag === 'text' ? textOf(node) : node.text]
  .map(part => (part ?? '').trim()).find(part => part !== '');
// What a subtree says, in order: a hidden target is still read, but no `aria-hidden`, inert or
// undisplayed subtree under it, nor a top-layer box written inside it (a hint).
const readable = (node, root = true) => {
  const unspoken = node.props.ariaHidden === 1 || node.props.inert === 1 || node.props.display === 'none';
  if (!root && (unspoken || node.props.topLayer === 1)) return [];
  const own = said(node);
  return own !== undefined ? [own] : node.children.flatMap(child => readable(child, false));
};
// Blocks read with a pause: ", " between them, or one space after terminal punctuation.
const joinBlocks = parts => parts.reduce((out, part) => out === '' ? part : `${out}${/[.!?:;。！？：；]$/.test(out) ? ' ' : ', '}${part}`, '');

/** What each element `node` names in `aria-describedby` says, in order; the device reads these after the name. */
export function described(screen, node) {
  const ids = node.props.ariaDescribedBy?.split(' ') ?? [];
  return ids.map(id => {
    const target = screen.queryAll(other => other.props.elementId === id);
    return target.length === 1 ? joinBlocks(readable(target[0])) : `<${target.length} elements with id ${id}>`;
  });
}

/** The spinner mark: the box that turns, whatever draws inside it. */
export const isSpinner = node => /"name":"spin"/.test(JSON.stringify(node.props.animation ?? ''));

/** The hint `node` names in `interestFor`, opened as the core's interest timer opens it; `undefined` when it names none. */
export async function hintOf(screen, node) {
  const id = node.props.interestFor;
  if (id === undefined) return undefined;
  screen.host.__lingxiaInterest(id, 0, true);
  await screen.settle();
  const [hint] = screen.queryAll(other => other.props.elementId === id);
  return hint;
}
