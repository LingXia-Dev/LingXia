import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { applyOps, emptyDrawing, parseDrawing, serializeDrawing } from './schema/index.ts';
import { opsBetween } from './schema/ops.ts';
import { isOrderKey, keyBetween } from './schema/order.ts';
import { addOps, copied, groupOps, moveOps } from './edit/edit.ts';
import { drawingToSvg } from './draw/svg.ts';
import { lostIn } from './source/whole.ts';
import { arrowBetween, byId, flow, run, shape } from './testing/make.mjs';

const file = (elements, extra = {}) => ({ type: 'excalidraw', version: 2, source: 'test', elements, appState: { viewBackgroundColor: '#ffffff' }, files: {}, ...extra });
const read = elements => parseDrawing(file(elements)).drawing;

describe('reading and writing files', () => {
  it('gives an unchanged file back byte for byte, with keys and types it does not know', () => {
    const drawing = flow();
    const source = JSON.parse(serializeDrawing(drawing));
    source.elements[0].customData = { tag: 'x' };
    source.elements[0].fromTheFuture = [1, { a: null }];
    source.elements.push({ ...source.elements[0], id: 'odd', type: 'hologram', index: 'a5', boundElements: [] });
    source.appState.gridSize = 20;
    source.somethingElse = true;
    const text = JSON.stringify(source, null, 2);
    const parsed = parseDrawing(text);
    assert.deepEqual(parsed.problems, []);
    assert.equal(serializeDrawing(parsed.drawing), text);
  });

  it('refuses what is not a drawing, and opens an empty file as an empty drawing', () => {
    for (const input of ['{', '[]', '{"type":"other","elements":[]}', '{"type":"excalidraw"}', 4, null]) {
      const { drawing, problems } = parseDrawing(input);
      assert.equal(drawing, null);
      assert.equal(problems[0].code, 'NOT_A_DRAWING');
    }
    assert.deepEqual(parseDrawing('  ').drawing, emptyDrawing());
  });

  it('keeps everything readable, giving an element without an id of its own a new one', () => {
    const { drawing, problems } = parseDrawing(file([{ id: 'a', type: 'rectangle', x: 0, y: 0, width: 5, height: 5 }, null, { type: 'ellipse' }, { id: 'a', type: 'ellipse' }]));
    assert.deepEqual(drawing.elements.map(({ id, type }) => [id, type]), [['a', 'rectangle'], ['element-2', 'ellipse'], ['a-2', 'ellipse']]);
    assert.deepEqual(problems.map(({ elementId }) => elementId), ['a-2']);
  });

  it('fills in what a hand-written element leaves out', () => {
    const [box, line, text, plain] = read([
      { id: 'a', type: 'rectangle', x: 10, y: 10, width: -40, height: 20 },
      { id: 'b', type: 'arrow', x: 5, y: 5, width: 30, height: 0, points: [[10, 0], [40, 0]] },
      { id: 'c', type: 'text', x: 0, y: 0, width: 10, height: 50, text: 'one\ntwo', fontSize: 20 },
      { id: 'd', type: 'line', x: 0, y: 0, width: 30, height: 0, points: [[0, 0], [30, 0]] },
    ]).elements;
    assert.deepEqual([box.x, box.width, box.strokeColor, box.opacity, box.isDeleted], [-30, 40, '#1e1e1e', 100, false]);
    assert.deepEqual([line.x, line.points, line.endArrowhead, line.startBinding], [15, [[0, 0], [30, 0]], 'arrow', null]);
    assert.deepEqual([line.elbowed, 'elbowed' in plain, plain.endArrowhead], [false, false, null]);
    assert.deepEqual([text.originalText, text.lineHeight, text.autoResize], ['one\ntwo', 1.25, true]);
  });

  it('brings elements of older files up to date', () => {
    const [box, line, text, arrow] = read([
      { id: 'a', type: 'rectangle', x: 0, y: 0, width: 100, height: 100, strokeSharpness: 'round', boundElementIds: ['d'] },
      { id: 'b', type: 'draw', x: 0, y: 0, width: 10, height: 10, points: [[0, 0], [10, 10]] },
      { id: 'c', type: 'text', x: 0, y: 0, width: 10, height: 35, text: 'hi', font: '28px Cascadia' },
      { id: 'd', type: 'arrow', x: 300, y: 50, width: 190, height: 0, points: [[0, 0], [-190, 0]], endArrowhead: 'dot', endBinding: { elementId: 'a', focus: 0, gap: 10 } },
    ]).elements;
    assert.deepEqual([box.roundness, box.strokeSharpness, box.boundElements], [{ type: 1 }, undefined, [{ id: 'd', type: 'arrow' }]]);
    assert.equal(line.type, 'line');
    assert.deepEqual([text.fontSize, text.fontFamily, text.font], [28, 3, undefined]);
    assert.equal(arrow.endArrowhead, 'circle');
    assert.equal(arrow.endBinding.elementId, 'a');
    assert.equal(arrow.endBinding.mode, 'orbit');
    assert.ok(arrow.endBinding.fixedPoint.every(value => value > 0.49 && value < 0.51), 'it was aimed at the middle');
  });

  // Every field that some version of the format had for words or how they look, with what is read from it and what stays in the file.
  const text = more => ({ id: 't', type: 'text', x: 0, y: 0, width: 80, height: 25, ...more });
  const shapeWith = more => ({ id: 't', type: 'rectangle', x: 0, y: 0, width: 80, height: 25, ...more });
  for (const [what, raw, expected] of [
    ['words in `text` alone', text({ text: 'Hi' }), { text: 'Hi', originalText: 'Hi' }],
    ['words in `originalText` alone', text({ originalText: 'Hi' }), { text: 'Hi', originalText: 'Hi' }],
    ['words in `rawText` alone', text({ text: '', rawText: 'Hi' }), { text: 'Hi', originalText: 'Hi', rawText: undefined }],
    ['words in `rawText` alone, beside empty ones', text({ text: '', originalText: '', rawText: 'Hi' }), { text: 'Hi', originalText: 'Hi', rawText: undefined }],
    ['`rawText` that says the same', text({ text: 'Hi', rawText: 'Hi' }), { text: 'Hi', originalText: 'Hi', rawText: undefined }],
    ['`rawText` with more in it', text({ text: 'Plan', rawText: '[[Plan]]' }), { text: 'Plan', originalText: 'Plan', rawText: '[[Plan]]' }],
    ['a wrapped `text` with its `originalText`', text({ text: 'a\nb', originalText: 'a b' }), { text: 'a\nb', originalText: 'a b' }],
    ['a `font`', text({ text: 'Hi', font: '20px Virgil' }), { fontSize: 20, fontFamily: 1, font: undefined }],
    ['a `font` with a list of names', text({ text: 'Hi', font: '20.5px "Cascadia", monospace' }), { fontSize: 20.5, fontFamily: 3, font: undefined }],
    ['a bold `font`', text({ text: 'Hi', font: 'bold 28px Helvetica' }), { fontSize: 28, fontFamily: 2, font: 'bold 28px Helvetica' }],
    ['a `font` nobody knows', text({ text: 'Hi', font: '24px Futura' }), { fontSize: 24, fontFamily: 'Futura', font: undefined }],
    ['a `font` that is none', text({ text: 'Hi', font: 'large' }), { fontSize: 20, font: 'large' }],
    ['a `font` beside the numbers that took its place', text({ text: 'Hi', font: '20px Virgil', fontSize: 36, fontFamily: 2 }), { fontSize: 36, fontFamily: 2 }],
    ['alignment and line height', text({ text: 'Hi', textAlign: 'center', verticalAlign: 'middle', lineHeight: 1.5, baseline: 18 }), { textAlign: 'center', verticalAlign: 'middle', lineHeight: 1.5, baseline: 18 }],
    ['colors, opacity and an angle', text({ text: 'Hi', strokeColor: 'red', backgroundColor: '#fff', opacity: 40, angle: 1 }), { strokeColor: 'red', backgroundColor: '#fff', opacity: 40, angle: 1 }],
    ['a link and data', text({ text: 'Hi', link: 'https://a.b', customData: { a: 1 } }), { link: 'https://a.b', customData: { a: 1 } }],
    ['the name of a frame', shapeWith({ type: 'frame', name: 'Sprint' }), { name: 'Sprint' }],
    ['round corners', shapeWith({ strokeSharpness: 'round' }), { roundness: { type: 1 }, strokeSharpness: undefined }],
    ['a field of a later version', text({ text: 'Hi', emphasis: 'strong' }), { emphasis: 'strong' }],
  ])
    it(`reads ${what} of any version, and saves it again`, () => {
      const { drawing, problems } = parseDrawing(file([raw]));
      const [element] = drawing.elements;
      const pick = from => Object.fromEntries(Object.keys(expected).map(key => [key, from[key]]));
      assert.deepEqual([pick(element), problems], [expected, []]);
      const again = JSON.parse(serializeDrawing(drawing));
      assert.deepEqual([pick(again.elements[0]), lostIn(file([raw]), again)], [expected, null]);
      assert.deepEqual(pick(parseDrawing(again).drawing.elements[0]), expected);
    });

  it('leaves lines that run backward where they are', () => {
    const [line] = read([{ id: 'a', type: 'arrow', x: 100, y: 50, width: -80, height: -20, points: [[0, 0], [-80, -20]] }]).elements;
    assert.deepEqual([line.x, line.y, line.points[1]], [100, 50, [-80, -20]]);
  });

  it('keeps what an element of a type it does not know hangs on', () => {
    const source = file([
      { id: 'box', type: 'rectangle', x: 0, y: 0, width: 50, height: 50, boundElements: [null, { id: 'odd', type: 'beam' }] },
      { id: 'odd', type: 'hologram', x: 0, y: 0, width: 5, height: 5, fileId: 'f1' },
    ], { files: { f1: { id: 'f1', mimeType: 'image/png', dataURL: 'data:image/png;base64,AA==', created: 1 }, f2: { id: 'f2', mimeType: 'image/png', dataURL: 'data:image/png;base64,AA==', created: 1 } } });
    const { drawing } = parseDrawing(source);
    assert.deepEqual(drawing.elements[0].boundElements, [{ id: 'odd', type: 'beam' }]);
    const moved = run(drawing, [{ op: 'update', id: 'box', set: { x: 5 } }]);
    assert.deepEqual(moved.elements[0].boundElements, [{ id: 'odd', type: 'beam' }]);
    assert.deepEqual(Object.keys(JSON.parse(serializeDrawing(moved)).files), ['f1']);
  });

  it('attaches a label that only its shape names', () => {
    const [box, label] = read([
      { id: 'box', type: 'rectangle', x: 0, y: 0, width: 50, height: 50, boundElements: [{ id: 'label', type: 'text' }] },
      { id: 'label', type: 'text', x: 0, y: 0, width: 5, height: 5, text: 'x' },
    ]).elements;
    assert.equal(label.containerId, 'box');
    assert.deepEqual(box.boundElements, [{ id: 'label', type: 'text' }]);
  });

  it('keeps each pressure with its point when a point is unreadable', () => {
    const [stroke] = read([{ id: 'a', type: 'freedraw', x: 0, y: 0, width: 9, height: 9, points: [[0, 0], null, [9, 9]], pressures: [0.1, 0.2, 0.3] }]).elements;
    assert.deepEqual(stroke.pressures, [0.1, 0.3]);
  });

  it('drops references to what is not there and mends one-sided ones', () => {
    const { elements } = read([
      { id: 'box', type: 'rectangle', x: 0, y: 0, width: 50, height: 50, boundElements: [{ id: 'gone', type: 'arrow' }], frameId: 'nowhere' },
      { id: 'label', type: 'text', x: 0, y: 0, width: 5, height: 5, text: 'x', containerId: 'box' },
      { id: 'lost', type: 'text', x: 0, y: 0, width: 5, height: 5, text: 'y', containerId: 'nowhere' },
    ]);
    assert.deepEqual(elements[0].boundElements, [{ id: 'label', type: 'text' }]);
    assert.equal(elements[0].frameId, null);
    const [, inGone] = read([{ id: 'f', type: 'frame', x: 0, y: 0, width: 99, height: 99, isDeleted: true }, { id: 'in', type: 'rectangle', x: 9, y: 9, width: 9, height: 9, frameId: 'f' }]).elements;
    assert.equal(inGone.frameId, null, 'a frame that is deleted holds nothing');
    assert.equal(elements[2].containerId, null);
  });

  it('writes only pictures still shown', () => {
    const picture = id => ({ id, mimeType: 'image/png', dataURL: 'data:,', created: 1 });
    const drawing = read([{ id: 'a', type: 'image', x: 0, y: 0, width: 5, height: 5, fileId: 'one' }]);
    const text = serializeDrawing({ ...drawing, files: { one: picture('one'), two: picture('two') } });
    assert.deepEqual(Object.keys(JSON.parse(text).files), ['one']);
  });
});

describe('a file with odd values', () => {
  it('is read with nothing, or an empty list, in their place', () => {
    const base = { x: 0, y: 0, width: 100, height: 80 };
    const drawing = read([
      { ...base, id: 'note', type: 'stickynote', created: 1e17 },
      { ...base, id: 'later', type: 'stickynote', created: 'yesterday' },
      { ...base, id: 'slice', type: 'ellipse', arc: { start: 0 } },
      { ...base, id: 'whole', type: 'ellipse', arc: { start: 1, sweep: 2 } },
      { ...base, id: 'box', type: 'rectangle', boundElements: {}, groupIds: ['g', 3, null] },
      { ...base, id: 'loud', type: 'rectangle', opacity: 900, strokeWidth: -2, roughness: 'very' },
    ]);
    assert.deepEqual(['note', 'later'].map(id => byId(drawing, id).created), [null, null]);
    assert.deepEqual([byId(drawing, 'slice').arc, byId(drawing, 'whole').arc], [null, { start: 1, sweep: 2 }]);
    assert.deepEqual([byId(drawing, 'box').boundElements, byId(drawing, 'box').groupIds], [[], ['g']]);
    const { opacity, strokeWidth, roughness } = byId(drawing, 'loud');
    assert.deepEqual([opacity, strokeWidth, roughness], [100, 2, 1]);
  });

  it('keeps every value that it cannot take, until somebody changes the field', () => {
    const start = arrowBetween(flow(), 'square', 'login', 'session', { elbowed: true });
    const [box, words, square] = ['login', 'login-text', 'square'].map(id => byId(start, id));
    const kinds = [box, { ...box, type: 'image', fileId: 'f', status: 'saved', scale: [1, 1], crop: null }, { ...box, type: 'frame', name: 'F' }, { ...box, type: 'stickynote', baseHeight: 80 }, { ...words, containerId: null }, square,
      { ...box, type: 'freedraw', points: [[0, 0], [50, 20], [90, 0]], pressures: [0.5, 0.5, 0.5], simulatePressure: false }];
    // The drawing makes these itself.
    const own = ['id', 'type', 'index', 'version', 'versionNonce', 'updated', 'seed', 'boundElements'];
    for (const element of kinds)
      for (const junk of [{}, [], 'x', 1e17, true, [null], [[1e17, 0], [0, 0]], { elementId: 'login', fixedPoint: [1e17, 0] }]) {
        const isSize = key => ['width', 'height'].includes(key) && element.points && element.type !== 'freedraw';
        const odd = Object.keys(element).filter(key => !own.includes(key) && !isSize(key)).map(key => ({ ...element, id: `odd-${key}`, boundElements: [], [key]: junk }));
        const { drawing } = parseDrawing(file([box, byId(start, 'session'), ...odd]));
        const moved = run(drawing, drawing.elements.map(({ id }) => ({ op: 'update', id, set: { opacity: 50 } })));
        const written = JSON.parse(serializeDrawing(moved));
        for (const { id, ...raw } of odd) {
          const key = id.slice(4);
          if (key !== 'opacity') assert.deepEqual(byId(written, id)?.[key], raw[key], `${element.type}: ${key} with ${JSON.stringify(junk)}`);
        }
        assert.equal(byId(written, 'odd-opacity').opacity, 50);
      }
  });

  it('can be drawn, copied, moved and grouped, whatever the field and the value', () => {
    const start = arrowBetween(flow(), 'square', 'login', 'session', { elbowed: true });
    const [box, words, straight, square] = ['login', 'login-text', 'arrow', 'square'].map(id => byId(start, id));
    const more = { ellipse: { arc: null }, stickynote: { created: 1, baseHeight: 80 }, image: { fileId: 'f', status: 'saved', scale: [1, 1], crop: null }, frame: { name: 'F' }, embeddable: { link: null }, hologram: { depth: 1 }, rectangle: {}, diamond: {} };
    const kinds = [...Object.entries(more).map(([type, fields]) => ({ ...box, ...fields, type, boundElements: [] })), { ...words, containerId: null }, words, straight, square,
      { ...straight, type: 'line', polygon: false, startBinding: null, endBinding: null },
      { ...box, type: 'freedraw', points: [[0, 0], [50, 20], [90, 0]], pressures: [0.5, 0.5, 0.5], simulatePressure: false, strokeOptions: { variability: 'variable', streamline: 0.5 } }];
    const finite = value => (typeof value === 'number' ? Number.isFinite(value) : !value || typeof value !== 'object' || Object.values(value).every(finite));
    for (const element of kinds) {
      const fields = new Set([...Object.keys(element), 'fixedSegments', 'containerId']);
      for (const junk of [null, {}, [], 'x', '', -1, 1e17, true, [null], [{ id: 5 }], [[1e17, 0], [0, 0]], { elementId: 'login', fixedPoint: [1e17, 0] }, { start: 1e17, sweep: -1 }]) {
        // One element for each field, so that a drawing tries them all.
        const odd = [...fields].filter(key => key !== 'type' && key !== 'id').map(key => ({ ...element, id: `odd-${key}`, [key]: junk }));
        const what = `${element.type} with ${JSON.stringify(junk)}`;
        const { drawing } = parseDrawing(file([box, byId(start, 'session'), ...odd]));
        assert.ok(finite(drawing.elements), what);
        const text = serializeDrawing(drawing);
        assert.equal(serializeDrawing(parseDrawing(text).drawing), text, `${what} is read the same again`);
        assert.doesNotMatch(drawingToSvg(drawing), /NaN|Infinity|undefined/, what);
        const ids = drawing.elements.map(({ id }) => id);
        for (const ops of [addOps(drawing, copied(drawing.elements, ids, 5, 5)), moveOps(drawing, ids, 5, 5), moveOps(drawing, ['login'], 5, 5), groupOps(drawing, ids)]) {
          const { drawing: next, problems } = applyOps(drawing, ops);
          assert.deepEqual(problems, [], what);
          assert.ok(finite(next.elements), what);
        }
      }
    }
  });
});

describe('ops', () => {
  it('apply together or not at all, saying which element and what it is now', () => {
    const drawing = flow();
    const { drawing: same, problems } = applyOps(drawing, [
      { op: 'update', id: 'login', set: { x: 9 } },
      { op: 'update', id: 'session', set: { x: 9 }, version: 0 },
      { op: 'delete', ids: ['nobody'] },
    ]);
    assert.equal(same, drawing);
    assert.deepEqual(problems.map(({ code, elementId }) => [code, elementId]), [['STALE_ELEMENT', 'session'], ['NO_ELEMENT', 'nobody']]);
    assert.equal(problems[0].current, byId(drawing, 'session'));
  });

  it('give the same element on both sides of a channel', () => {
    const drawing = flow();
    const ops = [{ op: 'update', id: 'login', set: { x: 40 } }, { op: 'reorder', ids: ['login'], after: 'session' }];
    assert.deepEqual(applyOps(drawing, ops, { at: 5 }).drawing, applyOps(structuredClone(drawing), structuredClone(ops), { at: 5 }).drawing);
    const { version, versionNonce, updated } = byId(applyOps(drawing, ops, { at: 5 }).drawing, 'login');
    assert.equal(version, byId(drawing, 'login').version + 1);
    assert.notEqual(versionNonce, byId(drawing, 'login').versionNonce);
    assert.equal(updated, 5);
  });

  it('never let an edit change what an element is', () => {
    const drawing = flow();
    for (const set of [{ id: 'x' }, { type: 'text' }, { version: 99 }, { isDeleted: true }, { seed: 1 }]) {
      const { drawing: same, problems } = applyOps(drawing, [{ op: 'update', id: 'login', set }]);
      assert.equal(same, drawing);
      assert.deepEqual(problems.map(({ code, elementId }) => [code, elementId]), [['BAD_OP', 'login']]);
      assert.equal(applyOps(drawing, [{ op: 'update', id: 'login', set }], { lenient: true }).drawing, drawing);
    }
  });

  it('turn a plain shape into another, and give only that back', () => {
    const { drawing, inverse, problems } = applyOps(flow(), [{ op: 'update', id: 'login', set: { type: 'ellipse' } }]);
    assert.deepEqual([problems, byId(drawing, 'login').type], [[], 'ellipse']);
    const later = applyOps(drawing, [{ op: 'update', id: 'login', set: { x: 500, customData: { task: 7 } } }]).drawing;
    const { type, x, customData } = byId(applyOps(later, inverse, { lenient: true }).drawing, 'login');
    assert.deepEqual([type, x, customData], ['rectangle', 500, { task: 7 }]);
    assert.equal(applyOps(flow(), [{ op: 'update', id: 'arrow', set: { type: 'ellipse' } }]).problems[0].code, 'BAD_OP');
  });

  it('never put another picture in the place of one, whose id it has', () => {
    const file = dataURL => ({ op: 'add-files', files: { p: { id: 'p', mimeType: 'image/png', dataURL, created: 1 } } });
    const { drawing } = applyOps(emptyDrawing(), [file('data:,a')]);
    assert.equal(applyOps(drawing, [file('data:,b')]).problems[0].code, 'BAD_OP');
    for (const [dataURL, lenient] of [['data:,a', false], ['data:,b', true]]) assert.equal(applyOps(drawing, [file(dataURL)], { lenient }).drawing.files.p.dataURL, 'data:,a');
  });

  it('refuse a field or a value that no element has, and name it', () => {
    const refused = (id, set) => applyOps(flow(), [{ op: 'update', id, set }]).problems.map(({ code, message }) => `${code} ${message}`).join();
    assert.match(refused('login', { hue: 'red' }), /BAD_OP .*"hue"/);
    assert.match(refused('login', { x: '12' }), /BAD_OP .*"x" must be a number within a billion of 0, not "12"/);
    assert.match(refused('login', { width: -5 }), /BAD_OP .*"width"/);
    assert.match(refused('login', { points: [[0, 0]] }), /BAD_OP .*"points"/);
    assert.equal(refused('login', { x: 12, strokeColor: '#e03131', link: null, customData: { any: [1] } }), '');
  });

  it('change and take back a field that only the file knows', () => {
    const drawing = read([{ id: 'a', type: 'rectangle', x: 0, y: 0, width: 5, height: 5, fromTheFuture: 1 }]);
    const { drawing: changed, inverse, problems } = applyOps(drawing, [{ op: 'update', id: 'a', set: { fromTheFuture: 2 } }]);
    assert.deepEqual(problems, []);
    assert.equal(byId(changed, 'a').fromTheFuture, 2);
    assert.equal(byId(run(changed, inverse, { lenient: true }), 'a').fromTheFuture, 1);
  });

  it('that change nothing give the same drawing back', () => {
    const drawing = flow();
    const ops = [{ op: 'update', id: 'login', set: { x: 0 } }, { op: 'reorder', ids: ['login'], after: null }, { op: 'background', color: '#ffffff' }, { op: 'delete', ids: [] }, { op: 'add', elements: [] }];
    const applied = applyOps(drawing, ops);
    assert.equal(applied.drawing, drawing);
    assert.deepEqual([applied.inverse, applied.touched.size], [[], 0]);
  });

  it('are taken back by their inverse, whatever the mix', () => {
    const drawing = flow();
    const ops = [
      { op: 'reorder', ids: ['login', 'arrow'], after: null },
      { op: 'update', id: 'session', set: { strokeColor: '#e03131', customData: { a: 1 } } },
      { op: 'delete', ids: ['login', 'login-text'] },
      { op: 'background', color: '#fffce8' },
      { op: 'add', elements: [{ id: 'new', type: 'ellipse', x: 0, y: 0, width: 5, height: 5 }], after: 'session' },
    ];
    const { drawing: changed, inverse } = applyOps(drawing, ops);
    const back = run(changed, inverse, { lenient: true });
    const plain = ({ elements, appState }) => ({ appState, elements: elements.map(({ version, versionNonce, index, customData, ...rest }) => ({ ...rest, customData: customData ?? null })) });
    assert.deepEqual(plain(back), plain(drawing));
  });

  it('between two states carry only what differs', () => {
    const drawing = flow();
    const moved = drawing.elements.map(element => (element.id === 'login' ? { ...element, x: 7 } : element));
    assert.deepEqual(opsBetween(drawing, moved), [{ op: 'update', id: 'login', set: { x: 7 }, version: byId(drawing, 'login').version }]);
    assert.deepEqual(opsBetween(drawing, drawing.elements), []);
  });

  it('keep order keys rising', () => {
    let drawing = flow();
    for (let i = 0; i < 40; i++) drawing = run(drawing, [{ op: 'reorder', ids: [drawing.elements[(i * 3) % drawing.elements.length].id], after: null }]);
    const keys = drawing.elements.map(({ index }) => index);
    assert.ok(keys.every(isOrderKey));
    assert.deepEqual(keys, [...keys].sort());
  });
});

describe('a file that is not quite right', () => {
  const label = (id, containerId, text, x, y) => ({ id, type: 'text', x, y, width: 50, height: 25, text, originalText: text, containerId });

  it('gives each of two shapes with one id the words that are on it', () => {
    const { elements } = read([shape('box', 'rectangle', 0, 0, 150, 80), label('t1', 'box', 'First', 10, 10), shape('box', 'rectangle', 300, 0, 150, 80), label('t2', 'box', 'Second', 310, 10)]);
    const on = text => elements.find(({ originalText }) => originalText === text).containerId;
    assert.deepEqual([on('First'), on('Second')], elements.filter(({ type }) => type === 'rectangle').map(({ id }) => id));
  });

  it('shows words above the shape they are on, also when they come before it', () => {
    const { elements } = read([label('words', 'box', 'Hello', 10, 10), shape('other', 'rectangle', 300, 0, 90, 90), shape('box', 'rectangle', 0, 0, 150, 80)]);
    assert.deepEqual(elements.map(({ id }) => id), ['other', 'box', 'words']);
  });

  it('keeps the stretches put by hand on a line that did not begin at its own place', () => {
    const [arrow] = read([{ id: 'a', type: 'arrow', elbowed: true, x: 100, y: 100, width: 100, height: 50, points: [[10, 0], [60, 0], [60, 50], [110, 50]], fixedSegments: [{ index: 2, start: [60, 0], end: [60, 50] }] }]).elements;
    const [{ index, start, end }] = arrow.fixedSegments;
    assert.deepEqual([start, end], [arrow.points[index - 1], arrow.points[index]]);
  });
});

it('there is a key below every key', () => {
  let key = keyBetween(null, null);
  for (const start of [key, `A${'0'.repeat(25)}1`, `A${'0'.repeat(26)}V`]) {
    key = start;
    for (let i = 0; i < 60; i++) {
      const lower = keyBetween(null, key);
      assert.ok(isOrderKey(lower) && lower < key, `${lower} under ${key}`);
      key = lower;
    }
  }
});
