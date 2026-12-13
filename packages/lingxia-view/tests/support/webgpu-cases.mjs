// Round-trip cases for every op of the WebGPU stream: for each op a "full" case (every optional
// present, extreme values, the other union forms) and a "minimal" one (only what is required).
// Each case holds the JS arguments and, worked out independently of the encoder, what native
// must decode. The Rust test decodes the encoder's words and compares; so does the Node test
// with its own decoder.
import * as ops from '../../src/runtime/webgpu/generated/stream.js';
import { Stream } from '../../src/runtime/webgpu/encode.js';

const { T, OPS, DICTS, ENUMS, UNIONS } = ops;
const STRINGS = ['λ-WGSL ✓ 🐉', ''];

/** The cases, each `{ op, variant, args, expect, ids }`; `ids` seeds the decoder's table. */
export function cases() {
  const out = [];
  for (const [name, args] of OPS) {
    for (const full of [true, false]) {
      let next = 1;
      const ids = {};
      const fresh = kind => { const id = next++; if (kind !== undefined) ids[id] = kind; return id; };
      // A value of `type` as JS passes it, and what native decodes, as JSON.
      const sample = (type, top) => {
        switch (type[0]) {
          case T.u32: return full ? [4294967295, 4294967295] : [0, 0];
          case T.i32: return full ? [-2147483648, -2147483648] : [7, 7];
          case T.u64: return full ? [2 ** 53 - 1, 2 ** 53 - 1] : [0, 0];
          case T.f32: return full ? [1.5, 1.5] : [0.25, 0.25];
          case T.f64: return full ? [-2.25, -2.25] : [0.5, 0.5];
          case T.bool: return [full, full];
          case T.u16c: return full ? [70000, 65535] : [2.5, 2];
          case T.str: return full ? [STRINGS[0], STRINGS[0]] : [STRINGS[1], STRINGS[1]];
          case T.bytes: return full ? [new Uint8Array([1, 2, 3, 4, 250]), [1, 2, 3, 4, 250]] : [new Uint8Array(0), []];
          case T.enum: { const values = ENUMS[type[1]]; const value = full ? values[values.length - 1] : values[0]; return [value, value]; }
          case T.id: {
            if (!full && type[2] === 1) return top ? [0, 0] : [null, 0];
            const kind = Math.log2(type[1] & -type[1]);
            const id = fresh(kind);
            return top ? [id, id] : [{ $id: id }, id];
          }
          case T.anyId: { const id = fresh(0); return [id, id]; }
          case T.new: { const id = fresh(); return [id, id]; }
          case T.opt: {
            if (!full) return [undefined, null];
            return sample(type[1], top);
          }
          case T.list: {
            if (!full) return [[], []];
            // Only a command's own id arguments arrive resolved; list items go through the walker.
            const a = sample(type[1], false), b = sample(type[1], false);
            return [[a[0], b[0]], [a[1], b[1]]];
          }
          case T.record: return full ? [{ a: 1.5, λ: -2.25 }, [['a', 1.5], ['λ', -2.25]]] : [{}, []];
          case T.dict: return dictionary(type[1]);
          case T.union: return union(UNIONS[type[1]], type[2]);
        }
        throw Error(`no sample for type ${type[0]}`);
      };
      const dictionary = index => {
        const input = {}, expect = {};
        for (const [member, type, mode, value] of DICTS[index][1]) {
          if (full || mode === 0) {
            const [given, decoded] = sample(type, false);
            input[member] = given;
            expect[member] = decoded;
          } else if (mode === 1) {
            expect[member] = defaulted(type, value);
          } else {
            expect[member] = null;
          }
        }
        return [input, expect];
      };
      // What a default decodes as.
      const defaulted = (type, value) => {
        switch (type[0]) {
          case T.dict: {
            const out = {};
            for (const [member, inner, mode, value] of DICTS[type[1]][1]) out[member] = mode === 1 ? defaulted(inner, value) : null;
            return out;
          }
          case T.union: return UNIONS[type[1]] === 'Origin3D' ? { x: 0, y: 0, z: 0 } : value;
          case T.record: return Object.entries(value);
          default: return value;
        }
      };
      const union = name => {
        switch (name) {
          case 'Extent3D': return full ? [{ width: 4, height: 5, depthOrArrayLayers: 6 }, { width: 4, height: 5, depthOrArrayLayers: 6 }] : [[4], { width: 4, height: 1, depthOrArrayLayers: 1 }];
          case 'Origin3D': return full ? [[1, 2, 3], { x: 1, y: 2, z: 3 }] : [{}, { x: 0, y: 0, z: 0 }];
          case 'Color': return full ? [[0.5, 0.25, -1.5, 1.5], { r: 0.5, g: 0.25, b: -1.5, a: 1.5 }] : [{ r: 0.5, g: 0.5, b: 0.5, a: 0.25 }, { r: 0.5, g: 0.5, b: 0.5, a: 0.25 }];
          case 'BindingResource': {
            if (!full) { const id = fresh(3); return [{ $id: id }, { resource: id, offset: 0, size: null }]; }
            const id = fresh(0);
            return [{ buffer: { $id: id }, offset: 256, size: 64 }, { resource: id, offset: 256, size: 64 }];
          }
          case 'Layout': {
            if (!full) return ['auto', 0];
            const id = fresh(5);
            return [{ $id: id }, id];
          }
        }
        throw Error(`no sample for union ${name}`);
      };
      const given = [], expect = { op: name };
      for (const [arg, type] of args) {
        const [input, decoded] = sample(type, true);
        given.push(input);
        expect[arg] = decoded;
      }
      out.push({ op: name, variant: full ? 'full' : 'minimal', args: given, expect, ids });
    }
  }
  return out;
}

/** Resolves the cases' `{ $id }` placeholders as a device resolves its objects. */
export const placeholders = {
  resolve: (value, mask, nullable, what) => {
    if (value === null || value === undefined) { if (nullable) return 0; throw TypeError(`${what}: required`); }
    if (typeof value !== 'object' || !('$id' in value)) throw TypeError(`${what}: not an object`);
    return value.$id;
  },
  isObject: value => value !== null && typeof value === 'object' && '$id' in value,
};

/** Encodes one case into a stream of its own: its words and arena. */
export function encode(item) {
  const s = new Stream();
  ops[item.op](s, ...item.args, placeholders);
  return { words: Array.from(s.words.subarray(0, s.length)), arena: Array.from(s.arena.subarray(0, s.arenaLength)) };
}

/** For the Rust test: every case, encoded, as JSON. */
export function publish() {
  globalThis.__webgpuCases = () => JSON.stringify(cases().map(item => ({ ...item, args: undefined, ...encode(item) })));
}
