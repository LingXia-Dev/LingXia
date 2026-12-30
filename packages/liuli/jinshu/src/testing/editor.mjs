/** An editor over a source with a file, driven by the words on it: one page, several on one source, or an app that starts again on the same device. */
import { wait } from './clock.mjs';
import { openerOf, renderPage } from './harness.mjs';
import { createJinshuSource, serveOn } from './source.mjs';
import { createJinshuSources } from '../source/index.ts';
import { documentToMarkdown, markdownToDocument, plainText } from '../schema/internal.ts';

const desk = { sizeClass: 'regular', pointer: 'fine', viewport: { width: 1280, height: 900 } };
export const labelOf = n => n.props.ariaLabel ?? n.props['aria-label'] ?? '';
const said = n => n.text || (n.children ?? []).map(said).join('');
const inline = runs => (runs ?? []).map(r => 'break' in r ? '⏎' : r.math !== undefined ? `$${r.math}$` : r.link ? `[${r.text}](${r.link})` : r.text).join('');
const blockLines = (blocks, depth = 0) => blocks.flatMap(b => {
  const pad = '  '.repeat(depth);
  const lines = {
    list: () => b.items.flatMap((item, i) => [`${{ task: item.checked ? '[x]' : '[ ]', ordered: `${(b.start ?? 1) + i}.` }[b.style] ?? '-'} ${inline(item.runs)}`, ...blockLines(item.blocks ?? [], 1)]),
    table: () => b.rows.map(row => `| ${row.cells.map(cell => inline(cell.runs)).join(' | ')} |`),
    heading: () => [`${'#'.repeat(b.level)} ${inline(b.runs)}`],
    code: () => ['```' + (b.language ?? ''), ...b.code.split('\n')],
    image: () => [`!${b.alt ?? ''}(${b.src})`],
    quote: () => ['>', ...blockLines(b.blocks, 1)],
    paragraph: () => [inline(b.runs)],
  }[b.type];
  return (lines?.() ?? [JSON.stringify(b)]).map(line => pad + line);
});
/** A document as the lines one reads: `# Heading`, `- item`, `[x] done`, `| cell |`, and what a block holds set in below it. */
export const linesOf = doc => [...(doc.title ? [`= ${doc.title}`] : []), ...blockLines(doc.blocks)];
const page = linked => `import { useView } from '@lingxia/view';
import { JinshuEditor, useJinshuNav } from ${JSON.stringify(`${linked}/src/index`)};
function Editor() {
  const { actions } = useView();
  const nav = useJinshuNav();
  return actions?.syncDoc ? <view>
    <button data-testid="undo" onClick={() => nav.undo()}><text>{nav.state.canUndo ? 'back' : '-'}</text></button>
    <button data-testid="redo" onClick={() => nav.redo()}><text>{nav.state.canRedo ? 'on' : '-'}</text></button>
    <JinshuEditor nav={nav} channel={actions.syncDoc} docKey="w" confirmLeave={false} tools={['find', 'history', 'markdown']} /></view> : <view />;
}
export function render() { return <page><Editor /></page>; }
`;
export async function open(format, doc, { media = true, ...more } = {}) {
  const isJson = format === 'json';
  const file = { text: isJson ? JSON.stringify(doc) : typeof doc === 'string' ? doc : documentToMarkdown(doc).text, version: 1, saves: 0 };
  const uploads = [];
  const source = createJinshuSource({
    key: 'w', format, saveMode: 'manual',
    load: async () => ({ text: file.text, version: `${file.version}` }),
    save: async ({ text, baseVersion }) => {
      if (baseVersion !== `${file.version}`) return { status: 'conflict', remoteVersion: `${file.version}`, remoteText: file.text };
      Object.assign(file, { text, version: file.version + 1, saves: file.saves + 1 });
      return { status: 'saved', version: `${file.version}` };
    },
    ...(typeof media === "object" ? { media } : media ? { media: { pick: async () => null, upload: async f => (uploads.push(f), { src: `https://cdn.example/${f.name}` }) } } : {}),
    ...(isJson ? { defaultDoc: doc } : { defaultText: file.text }), defaultVersion: '1', ...more,
  });
  return pageOn(source, { format, file, uploads });
}
const screensOn = new WeakMap();
/** A page over `source`. */
export async function pageOn(source, { format, file = {}, uploads = [], env = desk } = {}) {
  const isJson = format === 'json';
  const closed = [];
  const screen = await renderPage(page, { env, channels: { syncDoc: (params, channel) => serveOn(source, params, { send: msg => channel.send(msg), onData: fn => channel.onData(fn), closed: Promise.race([channel.closed ?? new Promise(() => {}), new Promise(r => closed.push(r))]) }) } });
  let peers = screensOn.get(source);
  if (!peers) screensOn.set(source, (peers = new Set()));
  peers.add(screen);
  await screen.settle();
  let picked = null, seenReq = 0;
  const rawField = () => screen.queryAll(n => (n.tag === 'textarea' || n.tag === 'input') && /^(Edit |Code$|Caption$|Document title$|List item|Header|Cell|Row )/.test(labelOf(n)))[0];
  const rawSelect = screen.selectText.bind(screen);
  screen.selectText = (node, start, end = start, lines) => {
    rawSelect(node, start, end, lines);
    picked = { start, end };
    seenReq = rawField()?.props.selectionRequest?.[0] ?? seenReq;
  };
  const byLabel = label => screen.queryAll(n => labelOf(n) === label && n.props.enabled !== 0)[0];
  const field = () => {
    const node = rawField();
    if (!node) { picked = null; return undefined; }
    const req = node.props.selectionRequest;
    if (req && req[0] > seenReq) { seenReq = req[0]; picked = { start: req[1], end: req[2] }; }
    if (picked && node.props.selection === undefined) node.props.selection = picked;
    return node;
  };
  const held = () => screen.queryAll(n => n.tag === 'textarea' && /selected$/.test(labelOf(n)))[0];
  const value = () => field()?.props.inputValue ?? '';
  const settle = async () => { await screen.settle(); };
  const rest = async ms => { screen.advance(ms); await Promise.all([wait(ms), screen.settle()]); await screen.settle(); };
  /** Opens the field of the text that reads `text`. */
  const into = async text => {
    if (field() && value() === text) return field();
    let node;
    const top = doc_().blocks.find(b => ['paragraph', 'heading'].includes(b.type) && plainText(b.runs) === text);
    if (doc_().title === text) node = byLabel('Edit document title') ?? screen.queryAll(n => n.tag === 'button' && labelOf(n).startsWith('Edit title'))[0];
    else if (top) node = openerOf(screen, top.id);
    else {
      node = screen.queryAll(n => n.tag !== 'textarea' && n.tag !== 'input' && (n.text === text || said(n) === text)).at(-1);
      while (node && node.tag !== 'button') node = node.parent;
    }
    if (!node) throw new Error(`no text "${text}" on the page`);
    screen.press(node);
    await screen.settle();
    if (!field()) throw new Error(`"${text}" opened no field`);
    return field();
  };
  const type = async (text, { at = value().length, by = 'letters' } = {}) => {
    if (by === 'letters') for (const c of text) { const was = value(); if (field().tag !== 'input') screen.selectText(field(), at, at); screen.type(field(), was.slice(0, at) + c + was.slice(at)); at += 1; await screen.settle(); }
    else { screen.type(field(), value().slice(0, at) + text + value().slice(at)); await screen.settle(); }
  };
  const key = async (k, sel) => { if (sel) screen.selectText(field(), sel[0], sel[1]); screen.key(field(), k, sel ? { selection: { start: sel[0], end: sel[1] } } : undefined); await screen.settle(); };
  const paste = async (event, at = value().length, end = at) => { screen.paste(field() ?? held(), { selection: { start: at, end }, ...event }); await screen.settle(); };
  const undo = async () => { screen.press(screen.getByTestId('undo')); await screen.settle(); };
  const redo = async () => { screen.press(screen.getByTestId('redo')); await screen.settle(); };
  const settleAll = () => Promise.all([...peers].map(s => s.settle()));
  const save = async () => { const p = source.save(); await settleAll(); const r = await p; await settleAll(); return r; };
  const doc_ = () => source.getState().doc;
  const stored = () => (isJson ? JSON.parse(file.text) : markdownToDocument(file.text).doc);
  const says = () => linesOf(doc_());
  /** Presses the button that is called or reads `name`. */
  const press = async (name, nth = 0) => {
    const node = screen.queryAll(n => n.tag === 'button' && n.props.enabled !== 0 && (labelOf(n) === name || (!labelOf(n) && n.children.some(c => c.text === name)))).at(nth);
    if (!node) throw new Error(`no button "${name}"`);
    screen.press(node);
    await screen.settle();
  };
  const texts = () => screen.nodes.filter(n => n.text).map(n => n.text);
  return { source, screen, close: () => { peers.delete(screen); closed.forEach(r => r({})); }, file, uploads, byLabel, field, held, value, settle, rest, into, type, key, paste, undo, redo, save, press, doc: doc_, says, stored, texts };
}
/** A device and a server that outlive the app: `start()` is a run of the app, or another window with a `disk` of its own. `kill()` ends a run where it is: it writes nothing more. */
export function world(format, doc, { saveMode = 'manual', ...more } = {}) {
  const isJson = format === 'json';
  const file = { text: isJson ? JSON.stringify(doc) : typeof doc === 'string' ? doc : documentToMarkdown(doc).text, version: 1, saves: [] };
  const disk = new Map();
  const storageOn = d => ({ get: async k => structuredClone(d.get(k)), set: async (k, v) => void d.set(k, structuredClone(v)), delete: async k => void d.delete(k) });
  const start = async ({ on = disk, env, ...own } = {}) => {
    let isKilled = false;
    const living = run => (...args) => (isKilled ? new Promise(() => {}) : run(...args));
    const documents = createJinshuSources(() => ({
      format, saveMode, storage: Object.fromEntries(Object.entries(storageOn(on)).map(([name, run]) => [name, living(run)])),
      load: async () => ({ text: file.text, version: `${file.version}` }),
      getVersion: async () => ({ version: `${file.version}` }),
      save: living(async ({ text, baseVersion }) => {
        if (baseVersion !== `${file.version}`) return { status: 'conflict', remoteVersion: `${file.version}`, remoteText: file.text };
        file.text = text; file.version += 1; file.saves.push(text);
        return { status: 'saved', version: `${file.version}` };
      }),
      media: { pick: async () => null, upload: async f => ({ src: `https://cdn.example/${f.name}` }) },
      ...more, ...own,
    }));
    const source = await documents.open('w');
    const e = await pageOn(source, { format, file, env });
    return Object.assign(e, { documents, kill: () => { isKilled = true; e.close(); } });
  };
  return { file, disk, start };
}
