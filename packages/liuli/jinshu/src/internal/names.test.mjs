// Whatever a document says, its page opens: the host refuses a page for one name too long or cut through a character.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { renderPage } from '../testing/harness.mjs';
import { checkDocument } from '../schema/validate.ts';
import * as fields from '../schema/fields.ts';
import { agentAs, createJinshuSource, serveOn } from '../testing/source.mjs';

const LINE = '极限描述函数在一点附近的变化趋势。';
/** The two rows of emoji put one across every place a name could be cut; one ends in what is no character. */
const TEXTS = { huge: LINE.repeat(1_500).slice(0, 24_000), long: LINE.repeat(120).slice(0, 2_000), pairs: '😀'.repeat(1_200), 'pairs, one off': `a${'😀'.repeat(1_200)}\ud83d\0` };

let made = 0;
const newId = () => `n${made++}`;
const paragraph = text => ({ type: 'paragraph', id: newId(), runs: inlines(text) });
const inlines = text => text.length > 12_000 ? [{ text }] : [
  { text },
  { text, bold: true, link: `https://example.com/${text}` },
  { math: text },
  { inline: 'x-test-chip', version: 1, id: newId(), attributes: { label: text }, fallback: text },
];
const recordOf = (specs, text, turn) => Object.fromEntries(specs.map(spec => [spec.name, valueOf(spec, text, turn)]).filter(([, value]) => value !== undefined));
/** A value for a field of any type; `turn` goes through what it may be. */
function valueOf(spec, text, turn) {
  switch (spec.type) {
    case 'id': return newId();
    case 'string': return spec.enum ? spec.enum[turn % spec.enum.length] : spec.languageTag ? 'en' : spec.name === 'vtt' ? `WEBVTT\n\n00:00.000 --> 00:09.000\n${text}` : spec.url ? `https://example.com/${text}` : text;
    case 'integer': case 'number': return spec.enum ? spec.enum[turn % spec.enum.length] : Math.max(1, spec.min ?? 1);
    case 'boolean': case 'true': return turn % 2 === 0 ? true : undefined;
    case 'object': return { label: text };
    case 'inlines': return inlines(text);
    case 'blocks': return [paragraph(text)];
    case 'items': return [0, 1].map(at => recordOf(fields.LIST_ITEM_FIELDS, text, at));
    case 'columns': return [recordOf(fields.COLUMN_FIELDS, text, turn), recordOf(fields.COLUMN_FIELDS, text, turn)];
    case 'rows': return [0, 1].map(() => recordOf(fields.TABLE_ROW_FIELDS, text, turn));
    case 'cells': return [recordOf(fields.TABLE_CELL_FIELDS, text, turn)];
    case 'chapters': return [recordOf(fields.CHAPTER_FIELDS, text, turn)];
    case 'subtitles': return [recordOf(fields.SUBTITLE_FIELDS, text, turn)];
    default: return undefined;
  }
}
const kinds = { ...fields.BLOCK_FIELDS, 'x-test-block': fields.CUSTOM_BLOCK_FIELDS };
/** A document of one kind of block, once for each value its choices take. */
function documentOf(kind, text) {
  made = 0;
  const specs = kinds[kind];
  const turns = Math.max(2, ...specs.map(spec => (spec.type === 'string' && spec.enum?.length) || 0));
  const doc = { version: 1, id: 'd', title: text, blocks: Array.from({ length: turns }, (_, turn) => {
    const block = { ...recordOf(specs, text, turn), type: kind };
    // An app's block holds words or blocks.
    if (block.runs && block.blocks) delete block[turn % 2 ? 'runs' : 'blocks'];
    return block;
  }) };
  assert.deepEqual(checkDocument(doc).filter(p => p.severity === 'error').map(p => p.message), [], `${kind} is a sound document`);
  return doc;
}
const DESK = { sizeClass: 'regular', pointer: 'fine', viewport: { width: 1280, height: 900 } };
const PHONE = { sizeClass: 'compact', pointer: 'coarse', viewport: { width: 390, height: 800 } };

async function openEditor(source, env) {
  const page = await renderPage(linked => `import { useView } from '@lingxia/view';
import { JinshuEditor } from ${JSON.stringify(`${linked}/src/JinshuEditor/JinshuEditor`)};
export function render() {
  const { actions } = useView();
  return actions?.syncDoc ? <page><JinshuEditor channel={actions.syncDoc} docKey="d" confirmLeave={false} /></page> : <view />;
}`, { env, channels: { syncDoc: (params, channel) => serveOn(source, params, channel) } });
  await page.settle();
  return page;
}
/** Opened, then each of its fields in turn. */
const edited = env => async doc => {
  const page = await openEditor(createJinshuSource({ key: 'd', defaultDoc: doc }), env);
  const blocks = () => page.queryAll(node => node.tag === 'button' && /^(Edit|Image|Video|Audio|File|Table|Custom)/.test(node.props.ariaLabel ?? ''));
  const count = blocks().length;
  assert.ok(count > 0 || doc.blocks[0].type === 'divider' || doc.blocks[0].type === 'code', `${doc.blocks[0].type} has a name to press`);
  for (let at = 0; at < count; at++) {
    const button = blocks()[at];
    if (button) page.press(button);
    await page.settle();
  }
};
const HOSTS = {
  reader: doc => renderPage(linked => `import { useView } from '@lingxia/view';
import { JinshuView } from ${JSON.stringify(`${linked}/src/index`)};
export function render() { return <page><JinshuView doc={useView().data.doc} userSelect="none" /></page>; }`, { data: { doc } }),
  comparison: (doc, kind) => renderPage(linked => `import { useView } from '@lingxia/view';
import { JinshuDiff } from ${JSON.stringify(`${linked}/src/JinshuDiff/JinshuDiff`)};
export function render() { const { before, after } = useView().data; return <page><JinshuDiff before={before} after={after} /></page>; }`, { data: { before: documentOf(kind, 'Other words'), after: { ...doc, blocks: [...doc.blocks, { type: 'quote', id: 'added', blocks: [{ type: 'image', id: 'pic', src: 'https://example.com/a.png', alt: doc.title }] }] } } }),
  editor: edited(DESK),
  'editor on a phone': edited(PHONE),
};

for (const [host, open] of Object.entries(HOSTS)) {
  test(`${host}: a block of any kind opens with any words in any field`, async () => {
    const failed = [];
    for (const kind of Object.keys(kinds)) {
      for (const [what, text] of Object.entries(TEXTS)) {
        try {
          await open(documentOf(kind, text), kind);
        } catch (error) {
          failed.push(`${kind}, ${what}: ${String(error.message).split('\n')[0].slice(0, 120)}`);
        }
      }
    }
    assert.deepEqual(failed, []);
  });
}

test('history, a waiting suggestion and a new title take any words too', async () => {
  for (const [what, text] of Object.entries(TEXTS)) {
    const said = [...text].slice(0, 1_000).join('');
    const source = createJinshuSource({ key: 'd', defaultDoc: { version: 1, id: 'd', title: `${text}?`, blocks: [{ type: 'paragraph', id: 'p', runs: [{ text: '😀 first' }] }, { type: 'paragraph', id: 'q', runs: [{ text: `${text} 😀` }] }] } });
    const agent = agentAs(source, { kind: 'agent', id: 'a', label: said });
    // The two faces share the first half of their pairs.
    agent.apply([{ op: 'edit', id: 'p', find: '😀', replace: '😁' }], { base: source.getState().revision, mode: 'direct' });
    agent.apply([{ op: 'edit', id: 'p', find: 'first', replace: 'second' }], { base: source.getState().revision, mode: 'direct', note: text });
    agent.apply([{ op: 'edit', id: 'q', find: '😀', replace: '😁' }], { base: source.getState().revision, mode: 'suggest', note: text });
    agent.apply([{ op: 'set-meta', title: `${said}!` }], { base: source.getState().revision, mode: 'suggest' });
    const page = await openEditor(source, DESK);
    page.press(page.queryAll(node => node.props.ariaLabel === 'History')[0]);
    await page.settle();
    const names = page.queryAll(node => / show in the document$/.test(node.props.ariaLabel ?? '')).map(node => node.props.ariaLabel);
    assert.equal(names.length, 2, `${what}: both steps have their name whole at its end`);
    assert.ok(names.some(name => /😁/.test(name)), names.join('|').slice(0, 200));
    const shown = page.queryAll(node => typeof node.text === 'string').map(node => node.text).join('');
    assert.ok(shown.includes('😁') && !/[\ud800-\udfff]/u.test(shown.split(text).join('')), `${what}: no half characters but those written`);
  }
});

test('what a name leaves out is read after it', async () => {
  const alt = `${LINE.repeat(120)}最后一句`;
  const latex = `${'x + '.repeat(300)}z`;
  const page = await HOSTS.reader({ version: 1, id: 'd', blocks: [{ type: 'image', id: 'i', src: 'https://example.com/a.png', alt }, { type: 'math', id: 'm', latex }] });
  for (const [end, name] of [['最后一句', '极限'], ['plus z', 'x plus']]) {
    const named = page.queryAll(node => node.props.ariaLabel?.startsWith(name))[0].props.ariaLabel;
    assert.ok(named.endsWith('…'), named.slice(-20));
    assert.equal(page.queryAll(node => node.text?.endsWith(end) && !node.props.ariaHidden).length, 1, end);
  }
});
