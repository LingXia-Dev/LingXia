import { formatAllows } from './profile.ts';
import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import * as schema from './index.ts';

const common = {
  version: 2,
  attributesSchema: { type: 'object', properties: { name: { type: 'string' } }, required: ['name'] },
  aiDescription: 'A label.',
  fallbackText: ({ name }) => name,
  upgrade: ({ label }) => ({ name: label.trim() }),
};
const block = schema.defineBlock({ ...common, type: 'x-test-label', content: 'none' });
const inline = schema.defineInline({ ...common, inline: block.type });

describe('custom block updates', () => {
  const stored = { type: block.type, id: 'a', version: 2, attributes: { name: 'A' }, fallback: 'A' };
  const doc = schema.createDocument({ blocks: [stored] });
  const update = (attributes, attributesSchema = block.attributesSchema) => schema.applyOps(doc,
    [{ op: 'update', id: 'a', attributes }],
    { registry: schema.createRegistry({ blocks: [{ ...block, attributesSchema }] }) });
  for (const [key, hint] of [
    ['attributes', /update.attributes/], ['fallback', /attributes/], ['version', /upgrade/],
    ['runs', /replace/], ['blocks', /replace/],
  ]) {
    it(`allows "${key}" only as a declared attribute`, () => {
      const patch = { [key]: 'B' };
      const declared = { ...common.attributesSchema, properties: { ...common.attributesSchema.properties, [key]: { type: 'string' } } };
      const allowed = update(patch, declared);
      assert.equal(allowed.status, 'applied');
      assert.deepEqual(allowed.doc.blocks[0].attributes, { name: 'A', ...patch });
      for (const attributesSchema of [{}, common.attributesSchema, { ...common.attributesSchema, additionalProperties: false }]) {
        const refused = update(patch, attributesSchema);
        assert.equal(refused.status, 'refused');
        assert.equal(refused.problems[0].code, 'UNKNOWN_FIELD');
        assert.match(refused.problems[0].message, hint);
      }
    });
  }
  it('keeps other keys and derives the fallback from the new attributes', () => {
    const result = update({ name: 'B', color: 'blue' });
    assert.deepEqual(result.doc.blocks[0], { ...stored, attributes: { name: 'B', color: 'blue' }, fallback: 'B' });
  });
});

for (const [kind, spec] of [['type', block], ['inline', inline]]) {
  describe(`attributesOf for ${kind === 'type' ? 'blocks' : 'inlines'}`, () => {
    const old = Object.freeze({ [kind]: spec[kind], id: 'a', version: 1, attributes: { label: ' A ' }, fallback: 'A' });
    const current = { ...old, version: 2, attributes: { name: 'B' } };
    for (const [what, value, expected] of [
      ['current', current, current.attributes],
      ['older', old, { name: 'A' }],
      ['newer', { ...current, version: 3 }, null],
      ['another type', { ...current, [kind]: 'x-test-other' }, null],
      ['built-in', kind === 'type' ? schema.paragraph('A') : schema.run('A'), null],
      ['invalid current attributes', { ...current, attributes: {} }, null],
      ['upgrade throws', { ...old, attributes: {} }, null],
    ]) it(what, () => assert.deepEqual(schema.attributesOf(spec, value), expected));
    it('rejects an invalid upgrade and reuses a successful one for the same spec', () => {
      assert.equal(schema.attributesOf({ ...spec, upgrade: () => ({}) }, old), null);
      assert.equal(schema.attributesOf(spec, old), schema.attributesOf(spec, old));
      assert.deepEqual(old.attributes, { label: ' A ' });
    });
  });
}

it('the Markdown operations offered to a model have the fields the file accepts', () => {
  const { operationsSchema: schemaFor } = schema.exportAiSchema({ format: 'markdown' });
  const ops = schemaFor.items.oneOf.flatMap(op => op.oneOf ?? op).map(op => op.properties);
  const of = name => ops.find(op => op.op.const === name);
  const attributes = of('update').attributes;
  assert.equal(attributes.additionalProperties, false);
  assert.ok(attributes.properties.alt && attributes.properties.checked && attributes.properties.headerRow);
  for (const key of ['width', 'filename', 'caption', 'poster', 'defaultOpen']) assert.ok(!(key in attributes.properties));
  assert.ok(!of('table-column').width && !of('set-meta').title && of('set-meta').meta.properties.frontMatter);
  const { blocks, inlines } = schemaFor.$defs;
  for (const shape of blocks.oneOf) {
    const type = shape.properties.type.const;
    assert.ok(formatAllows('markdown', { block: type }));
    for (const field of Object.keys(shape.properties)) assert.ok(formatAllows('markdown', { block: type, field }));
  }
  const marks = inlines.oneOf.find(variant => variant.properties.text).properties;
  for (const mark of Object.keys(marks).filter(name => name !== 'text')) assert.ok(formatAllows('markdown', { mark }));
  assert.ok(marks.link && marks.bold);
});
