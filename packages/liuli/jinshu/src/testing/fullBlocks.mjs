import assert from 'node:assert/strict';
import { BLOCK_FIELDS, CUSTOM_BLOCK_FIELDS, INLINE_FIELDS, PARTS } from '../schema/fields.ts';
import { paragraph } from '../schema/helpers.ts';

/** A block of `type` with every field it can have, read from the table of fields: each that holds words has one of its own. */
function fullBlock(type, without) {
  const words = [];
  const word = name => {
    words.push([name, `w${type.replace(/\W/g, '')}${words.length}q`]);
    return words.at(-1)[1];
  };
  let made = 0;
  const id = () => `${type.slice(0, 9)}-${made++}`;
  const valueOf = (spec, at) => {
    const name = `${at}.${spec.name}`;
    const parts = PARTS[spec.type];
    if (parts) return [0, 1].map(() => record(parts, name));
    switch (spec.type) {
      case 'id': return id();
      case 'inlines': return [{ text: word(name) }, { text: ' ' }, record(INLINE_FIELDS.atom, name), { text: ' ' }, { math: word(`${name} math`) }];
      case 'blocks': return [paragraph(word(name), { id: id() })];
      case 'object': return { of: 'hidden' };
      case 'boolean': case 'true': return true;
      case 'integer': return spec.name === 'atMs' ? 1000 * made++ : spec.enum?.[1] ?? Math.max(1, spec.min ?? 1) + (spec.default === 1 ? 1 : 0);
      case 'number': return 1;
      case 'number-list': case 'integer-list': return spec.name === 'widths' ? [1, 1] : [1];
      case 'enum-list': return [spec.enum[1], spec.enum[1]];
      case 'string':
        if (spec.enum) return spec.enum.find(one => one !== spec.default);
        if (spec.holds === 'address' || spec.url) return `https://files.example/${made++}.bin`;
        if (spec.holds === 'words') return spec.name === 'vtt' ? `WEBVTT\n\n00:00.000 --> 00:02.000\n${word(name)}` : word(name);
        return { type, inline: 'x-app-mention', language: 'ts', lang: 'en', mimeType: 'application/pdf' }[spec.name] ?? assert.fail(`what "${name}" may be: say it here`);
      default: return assert.fail(`${name}: a field of type "${spec.type}" is new here`);
    }
  };
  function record(fields, at) {
    return Object.fromEntries(fields.map(spec => [spec.name, valueOf(spec, at)]));
  }
  return { type, block: record((BLOCK_FIELDS[type] ?? CUSTOM_BLOCK_FIELDS).filter(({ name }) => name !== without), type), words };
}
/** One of every type; a custom block holds text or blocks, not both. */
export const fullBlocks = () => [...Object.keys(BLOCK_FIELDS).map(type => fullBlock(type)), fullBlock('x-app-card', 'blocks'), fullBlock('x-app-panel', 'runs')];
