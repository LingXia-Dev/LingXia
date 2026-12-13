// A decoder of the WebGPU stream written apart from the encoder and from native's: for the Node
// round-trip test, it reads words and arena by the generated tables into the cases' JSON.
import * as ops from '../../src/runtime/webgpu/generated/stream.js';

const { T, OPS, DICTS, ENUMS, OP_BITS } = ops;
const utf8 = new TextDecoder('utf-8', { fatal: true });

export function decode(words, arena) {
  const out = [];
  let at = 0;
  const f32 = new Float32Array(1), f32w = new Uint32Array(f32.buffer);
  const f64 = new Float64Array(1), f64w = new Uint32Array(f64.buffer);
  while (at < words.length) {
    const header = words[at];
    const code = header & ((1 << OP_BITS) - 1), length = header >>> OP_BITS;
    const end = at + length;
    let i = at + 1;
    const word = () => { if (i >= end) throw Error(`op ${code} ran past its words`); return words[i++]; };
    const read = type => {
      switch (type[0]) {
        case T.u32: case T.u16c: case T.id: case T.new: case T.anyId: return word();
        case T.i32: return word() | 0;
        case T.u64: { const low = word(), high = word(); return high * 4294967296 + low; }
        case T.f32: f32w[0] = word(); return f32[0];
        case T.f64: f64w[0] = word(); f64w[1] = word(); return f64[0];
        case T.bool: return word() === 1;
        case T.enum: return ENUMS[type[1]][word()];
        case T.str: { const offset = word(), size = word(); return utf8.decode(new Uint8Array(arena.slice(offset, offset + size))); }
        case T.bytes: { const offset = word(), size = word(); return Array.from(arena.slice(offset, offset + size)); }
        case T.opt: return word() ? read(type[1]) : null;
        case T.list: { const count = word(), items = []; for (let k = 0; k < count; k++) items.push(read(type[1])); return items; }
        case T.record: { const count = word(), items = []; for (let k = 0; k < count; k++) { const key = read([T.str]); items.push([key, read(type[1])]); } return items; }
        case T.dict: {
          const value = {};
          for (const [member, inner, mode] of DICTS[type[1]][1]) value[member] = read(mode === 2 ? [T.opt, inner] : inner);
          return value;
        }
        case T.union: return read(type[2]);
      }
      throw Error(`type ${type[0]}`);
    };
    const [name, args] = OPS[code - 1];
    const command = { op: name };
    for (const [arg, type] of args) command[arg] = read(type);
    if (i !== end) throw Error(`${name} left ${end - i} words`);
    out.push(command);
    at = end;
  }
  return out;
}
