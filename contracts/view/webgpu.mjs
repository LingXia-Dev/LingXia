// The WebGPU command stream, from webgpu-stream.json: the JS opcode table and encoders, the Rust
// decoder's tables and typed commands. Descriptor semantics stay hand-written on both sides.
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { contractsRoot } from './schema.mjs';

const header = '// Generated from contracts/view/webgpu-stream.json; do not edit.\n';

// Type codes shared by both sides' tables.
export const T = { u32: 0, i32: 1, u64: 2, f32: 3, f64: 4, bool: 5, u16c: 6, str: 7, bytes: 8, enum: 9, id: 10, anyId: 11, new: 12, opt: 13, list: 14, record: 15, dict: 16, union: 17 };
const SCALARS = ['u32', 'i32', 'u64', 'f32', 'f64', 'bool', 'u16c', 'str', 'bytes'];
export const OP_BITS = 10;

export async function readStream() {
  return JSON.parse(await readFile(join(contractsRoot, 'webgpu-stream.json'), 'utf8'));
}

/** Parses a type string into `{ t, ... }`. */
export function parseType(text, stream) {
  if (SCALARS.includes(text)) return { t: text };
  const [head, ...rest] = text.split(':');
  const tail = rest.join(':');
  switch (head) {
    case 'enum': {
      const index = Object.keys(stream.enums).indexOf(tail);
      if (index < 0) throw Error(`webgpu-stream.json: unknown enum ${tail}`);
      return { t: 'enum', e: index, name: tail };
    }
    case 'id': case 'id?': {
      if (tail === '*') return { t: 'anyId' };
      const kinds = tail.split('|').map(kind => {
        const index = stream.kinds.indexOf(kind);
        if (index < 0) throw Error(`webgpu-stream.json: unknown kind ${kind}`);
        return index;
      });
      return { t: 'id', mask: kinds.reduce((mask, kind) => mask | (1 << kind), 0) >>> 0, nullable: head === 'id?', kinds };
    }
    case 'new': {
      const kind = stream.kinds.indexOf(tail);
      if (kind < 0) throw Error(`webgpu-stream.json: unknown kind ${tail}`);
      return { t: 'new', kind };
    }
    case 'opt': case 'list': case 'record': return { t: head, of: parseType(tail, stream) };
    case 'dict': {
      const index = Object.keys(stream.dictionaries).indexOf(tail);
      if (index < 0) throw Error(`webgpu-stream.json: unknown dictionary ${tail}`);
      return { t: 'dict', d: index, name: tail };
    }
    case 'union': {
      const index = Object.keys(stream.unions).indexOf(tail);
      if (index < 0) throw Error(`webgpu-stream.json: unknown union ${tail}`);
      return { t: 'union', u: index, name: tail, wire: parseType(stream.unions[tail], stream) };
    }
  }
  throw Error(`webgpu-stream.json: unknown type ${text}`);
}

/** A dictionary member: `T!` required, `T=v` defaulted, otherwise optional (encoded `opt:T`). */
export function parseMember(text, stream) {
  const required = text.endsWith('!');
  const eq = text.indexOf('=');
  if (required) return { type: parseType(text.slice(0, -1), stream), mode: 0 };
  if (eq >= 0) {
    const raw = text.slice(eq + 1);
    const value = raw.startsWith("'") ? raw.slice(1, -1) : JSON.parse(raw);
    return { type: parseType(text.slice(0, eq), stream), mode: 1, value };
  }
  return { type: parseType(text, stream), mode: 2 };
}

/** The type as the stream carries it: an optional member is `opt:T`. */
const wireMember = member => member.mode === 2 ? { t: 'opt', of: member.type } : member.type;

function validate(stream) {
  if (stream.ops.length >= 1 << OP_BITS) throw Error('webgpu-stream.json: too many ops');
  const names = new Set();
  for (const op of stream.ops) {
    if (names.has(op.name)) throw Error(`webgpu-stream.json: op ${op.name} twice`);
    names.add(op.name);
    for (const [, type] of op.args) parseType(type, stream);
  }
  for (const [name, members] of Object.entries(stream.dictionaries))
    for (const [member, text] of Object.entries(members)) {
      try { parseMember(text, stream); } catch (error) { throw Error(`${name}.${member}: ${error.message}`); }
    }
  if (stream.kinds.length > 31) throw Error('webgpu-stream.json: kinds must fit a u32 mask');
}

// ---------------------------------------------------------------------------------------------
// JS

/** A type as the JS table holds it: a small array, `[code, ...]`. */
function jsType(type) {
  switch (type.t) {
    case 'enum': return [T.enum, type.e];
    case 'id': return [T.id, type.mask, type.nullable ? 1 : 0];
    case 'new': return [T.new, type.kind];
    case 'opt': case 'list': case 'record': return [T[type.t], jsType(type.of)];
    case 'dict': return [T.dict, type.d];
    case 'union': return [T.union, type.u, jsType(type.wire)];
    default: return [T[type.t]];
  }
}

const camel = name => name[0].toUpperCase() + name.slice(1);
const isScalarArg = type => ['u32', 'i32', 'u64', 'f32', 'f64', 'bool', 'u16c', 'enum', 'id', 'anyId', 'new', 'str', 'bytes'].includes(type.t)
  || (type.t === 'opt' && ['u32', 'i32', 'u64', 'f32', 'f64', 'bool', 'enum', 'id'].includes(type.of.t))
  || (type.t === 'list' && type.of.t === 'u32');

// One argument written straight into the words: scalars converted with the IDL fast paths.
// An identifier read twice costs nothing and calls no getter, so its integer test is inlined: the
// conversion call runs only off the fast path. Other expressions convert through the call.
const isName = value => /^[A-Za-z_$][\w$]*$/.test(value);
function jsWrite(type, value, what) {
  if (isName(value)) {
    if (type.t === 'u32') return `a[n++] = typeof ${value} === 'number' && (${value} >>> 0) === ${value} ? ${value} : u32(${value}, ${what});`;
    if (type.t === 'i32') return `a[n++] = typeof ${value} === 'number' && (${value} | 0) === ${value} ? ${value} : i32(${value}, ${what});`;
    if (type.t === 'u64') return `{ const v = typeof ${value} === 'number' && (${value} >>> 0) === ${value} ? ${value} : u64(${value}, ${what}); a[n++] = v >>> 0; a[n++] = (v / 4294967296) >>> 0; }`;
  }
  switch (type.t) {
    case 'u32': return `a[n++] = u32(${value}, ${what});`;
    case 'u16c': return `a[n++] = clampU16(${value});`;
    case 'i32': return `a[n++] = i32(${value}, ${what});`;
    case 'bool': return `a[n++] = ${value} ? 1 : 0;`;
    case 'f32': return `s.f32[n++] = float(${value}, ${what});`;
    case 'u64': return `{ const v = u64(${value}, ${what}); a[n++] = v >>> 0; a[n++] = (v / 4294967296) >>> 0; }`;
    case 'f64': return `{ F64[0] = double(${value}, ${what}); a[n++] = F64W[0]; a[n++] = F64W[1]; }`;
    case 'enum': return `a[n++] = enumIndex(ENUM_INDEX[${type.e}], ${value}, ${what});`;
    case 'id': case 'anyId': case 'new': return `a[n++] = ${value};`;
    case 'str': return `s.length = n; s.str(string(${value}, ${what})); n = s.length; s.reserve(MOST); a = s.words;`;
    case 'bytes': return `s.length = n; s.bytes(${value}, ${what}); n = s.length; s.reserve(MOST); a = s.words;`;
    case 'opt': return `if (${value} === undefined) a[n++] = 0; else { a[n++] = 1; ${jsWrite(type.of, value, what)} }`;
    case 'list': {
      const item = type.of.t === 'u32' ? `u32(list[i], ${what})` : 'list[i]';
      // Growth copies words up to the length, so the length is n for the copy and back after: an inline
      // command still commits only at its end.
      return `{ const list = ${value}, count = list.length >>> 0; if (n + count + MOST > s.capacity) { const at = s.length; s.length = n; s.reserve(count + MOST); s.length = at; a = s.words; } a[n++] = count; for (let i = 0; i < count; i++) a[n++] = ${item}; }`;
    }
  }
  throw Error(`no inline write for ${type.t}`);
}

function jsOps(stream) {
  const lines = [], types = new Map();
  // Table types of walked arguments, made once.
  const typeConst = type => {
    const text = JSON.stringify(jsType(type));
    if (!types.has(text)) types.set(text, `TY${types.size}`);
    return types.get(text);
  };
  stream.ops.forEach((op, index) => {
    const code = index + 1;
    const args = op.args.map(([name, text]) => ({ name, type: parseType(text, stream) }));
    const fixed = args.every(arg => isScalarArg(arg.type));
    // Only a command whose arguments all fit inline commits nothing before its end: the rest
    // roll back on a throw.
    const inline = args.every(({ type }) => isScalarArg(type) && !['str', 'bytes'].includes(type.t));
    const params = ['s', ...args.map(arg => arg.name), ...(fixed ? [] : ['ctx'])].join(', ');
    const what = name => JSON.stringify(`${op.name}: ${name}`);
    // Words an inline write may take at most; lists, strings and dictionaries reserve their own.
    const most = 1 + args.reduce((sum, { type }) => sum + (['u64', 'f64'].includes(type.t) ? 2 : type.t === 'opt' ? 3 : ['str', 'bytes'].includes(type.t) ? 2 : 1), 0);
    const body = args.map(({ name, type }) => isScalarArg(type)
      ? `  ${jsWrite(type, name, what(name))}`
      : `  s.length = n; s.value(${typeConst(type)}, ${name}, ${what(name)}, ctx); n = s.length; s.reserve(MOST); a = s.words;`);
    lines.push(`/** \`${op.name}\` (${code}). */`);
    lines.push(`export function ${op.name}(${params}) {`);
    if (inline) {
      // The hot path, inlined: an inline command reserves its words, writes them and commits,
      // with no call but the conversions off their fast paths. A throw writes nothing past
      // \`length\`, so it needs no rollback.
      lines.push(`  const MOST = ${most}, start = s.length;`);
      lines.push(`  if (start + MOST > s.capacity) s.reserve(MOST);`);
      lines.push(`  ${args.some(({ type }) => type.t === 'list') ? 'let' : 'const'} a = s.words;`);
      lines.push(`  let n = start + 1;`);
      lines.push(...body);
      lines.push(`  a[start] = ${code} | ((n - start) << ${OP_BITS});`);
      lines.push(`  s.length = n;`);
      lines.push(`  if (start === 0) s.onFirst?.();`);
    } else {
      lines.push(`  const MOST = ${most}, start = s.begin(MOST);`);
      lines.push(`  let a = s.words, n = start + 1;`);
      lines.push('  try {', ...body.map(line => `  ${line}`), '  } catch (error) { s.rollback(start); throw error; }');
      lines.push(`  s.end(start, n, ${code});`);
    }
    lines.push('}');
  });
  return [...[...types].map(([text, name]) => `const ${name} = ${text};`), ...lines].join('\n');
}

function js(stream) {
  const enums = Object.values(stream.enums);
  const dicts = Object.entries(stream.dictionaries).map(([name, members]) => [name, Object.entries(members).map(([member, text]) => {
    const parsed = parseMember(text, stream);
    return parsed.mode === 1 ? [member, jsType(parsed.type), parsed.mode, parsed.value] : [member, jsType(parsed.type), parsed.mode];
  })]);
  return `${header}// The opcode table and one encoder per op. Scalar arguments arrive unconverted and are converted
// here with the IDL fast paths; ids arrive resolved. Dictionaries and unions go through the stream's
// table walker (encode.js), which converts as it writes and rolls the command back on a throw.
import { u32, i32, u64, float, double, string, enumIndex, clampU16, F64, F64W } from '../encode-support.js';

export const OP_BITS = ${OP_BITS};
/** Type codes of the tables below. */
export const T = Object.freeze(${JSON.stringify(T)});
export const KINDS = Object.freeze(${JSON.stringify(stream.kinds)});
export const KIND = Object.freeze({ ${stream.kinds.map((kind, index) => `${kind}: ${index}`).join(', ')} });
export const UNIONS = Object.freeze(${JSON.stringify(Object.keys(stream.unions))});
export const ENUM_NAMES = Object.freeze(${JSON.stringify(Object.keys(stream.enums))});
export const ENUMS = [
${enums.map(values => `  ${JSON.stringify(values)},`).join('\n')}
];
/** Per enum, value → index. */
export const ENUM_INDEX = ENUMS.map(values => new Map(values.map((value, index) => [value, index])));
/** \`[name, [[member, type, mode, default?]]]\`: mode 0 required, 1 defaulted, 2 optional. */
export const DICTS = [
${dicts.map(entry => `  ${JSON.stringify(entry)},`).join('\n')}
];
export const OPS = [
${stream.ops.map(op => `  ${JSON.stringify([op.name, op.args.map(([name, text]) => [name, jsType(parseType(text, stream))])])},`).join('\n')}
];
export const OP = Object.freeze({ ${stream.ops.map((op, index) => `${op.name}: ${index + 1}`).join(', ')} });

${jsOps(stream)}
`;
}

// ---------------------------------------------------------------------------------------------
// Rust

const snake = name => name.replace(/([A-Z])/g, '_$1').toLowerCase().replace(/^_/, '');
const rustName = name => ({ type: 'kind', ref: 'reference' })[name] ?? snake(name);

function rustTy(type) {
  switch (type.t) {
    case 'u32': return 'Ty::U32';
    case 'i32': return 'Ty::I32';
    case 'u64': return 'Ty::U64';
    case 'f32': return 'Ty::F32';
    case 'f64': return 'Ty::F64';
    case 'bool': return 'Ty::Bool';
    case 'u16c': return 'Ty::U16c';
    case 'str': return 'Ty::Str';
    case 'bytes': return 'Ty::Bytes';
    case 'enum': return `Ty::Enum(${type.e})`;
    case 'id': return `Ty::Id { kinds: 0x${type.mask.toString(16)}, nullable: ${type.nullable} }`;
    case 'anyId': return 'Ty::AnyId';
    case 'new': return `Ty::New(${type.kind})`;
    case 'opt': return `Ty::Opt(&${rustTy(type.of)})`;
    case 'list': return `Ty::List(&${rustTy(type.of)})`;
    case 'record': return `Ty::Record(&${rustTy(type.of)})`;
    case 'dict': return `Ty::Dict(${type.d})`;
    case 'union': return `Ty::Union(${type.u}, &${rustTy(type.wire)})`;
  }
  throw Error(type.t);
}

// A typed field of a command, and how it is read.
function rustField(type) {
  const scalar = { u32: ['u32', 'r.u32()?'], u16c: ['u32', 'r.u32()?'], i32: ['i32', 'r.i32()?'], u64: ['u64', 'r.u64()?'], f32: ['f32', 'r.f32()?'], f64: ['f64', 'r.f64()?'], bool: ['bool', 'r.bool()?'] };
  if (scalar[type.t]) return scalar[type.t];
  switch (type.t) {
    case 'str': return ["&'a str", 'r.str()?'];
    case 'bytes': return ["&'a [u8]", 'r.bytes()?'];
    case 'enum': return ['u32', `r.enumeration(${type.e})?`];
    case 'id': return ['u32', `r.id(0x${type.mask.toString(16)}, ${type.nullable}, ids)?`];
    case 'anyId': return ['u32', 'r.any_id(ids)?'];
    case 'new': return ['u32', `r.new_id(${type.kind}, ids)?`];
    case 'opt':
      if (['u32', 'i32', 'u64', 'f32', 'f64', 'bool', 'enum', 'id'].includes(type.of.t)) {
        const [inner, read] = rustField(type.of);
        return [`Option<${inner}>`, `if r.bool()? { Some(${read}) } else { None }`];
      }
      break;
    case 'list':
      if (type.of.t === 'u32') return ["Words<'a>", 'r.words()?'];
      if (type.of.t === 'id') return ["Words<'a>", `r.ids(0x${type.of.mask.toString(16)}, ${type.of.nullable}, ids)?`];
      break;
  }
  return ["Value<'a>", `r.value(&${rustTy(type)}, ids)?`];
}

function rust(stream) {
  const dicts = Object.entries(stream.dictionaries);
  const ops = stream.ops.map(op => ({ name: op.name, variant: camel(op.name), args: op.args.map(([name, text]) => ({ name, field: rustName(name), type: parseType(text, stream) })) }));
  const variants = ops.map(op => op.args.length
    ? `    ${op.variant} { ${op.args.map(arg => `${arg.field}: ${rustField(arg.type)[0]}`).join(', ')} },`
    : `    ${op.variant},`);
  const decodes = ops.map((op, index) => op.args.length
    ? `        ${index + 1} => Command::${op.variant} { ${op.args.map(arg => `${arg.field}: ${rustField(arg.type)[1]}`).join(', ')} },`
    : `        ${index + 1} => Command::${op.variant},`);
  const json = ops.map(op => {
    const fields = op.args.map(arg => `"${arg.name}": json_field(&${rustTy(arg.type)}, ${arg.field})`);
    return op.args.length
      ? `            Command::${op.variant} { ${op.args.map(arg => arg.field).join(', ')} } => serde_json::json!({ "op": "${op.name}", ${fields.join(', ')} }),`
      : `            Command::${op.variant} => serde_json::json!({ "op": "${op.name}" }),`;
  });
  return `${header}//! The stream's opcode table, type tables and typed commands. The reader is in \`stream.rs\`.
#![allow(clippy::all)]
use super::stream::{Ids, Reader, StreamError, Ty, Value, Words, json_field};

/// Opcode bits of a header word; the rest is the command's word count.
pub const OP_BITS: u32 = ${OP_BITS};
pub const KINDS: &[&str] = &${JSON.stringify(stream.kinds)};
pub const UNIONS: &[&str] = &${JSON.stringify(Object.keys(stream.unions))};
pub const ENUM_NAMES: &[&str] = &${JSON.stringify(Object.keys(stream.enums))};
pub const ENUMS: &[&[&str]] = &[
${Object.values(stream.enums).map(values => `    &${JSON.stringify(values)},`).join('\n')}
];
/// \`(name, members)\`; an optional member's type is \`Ty::Opt\`.
pub const DICTS: &[(&str, &[(&str, Ty)])] = &[
${dicts.map(([name, members]) => `    ("${name}", &[${Object.entries(members).map(([member, text]) => `("${member}", ${rustTy(wireMember(parseMember(text, stream)))})`).join(', ')}]),`).join('\n')}
];
pub const OPS: &[(&str, &[(&str, Ty)])] = &[
${stream.ops.map(op => `    ("${op.name}", &[${op.args.map(([name, text]) => `("${name}", ${rustTy(parseType(text, stream))})`).join(', ')}]),`).join('\n')}
];

/// One decoded command; arguments borrow the stream's words and arena.
#[derive(Debug)]
pub enum Command<'a> {
${variants.join('\n')}
}

/// Reads the arguments of op \`code\`; the header was read.
pub(super) fn decode_args<'a>(code: u32, r: &mut Reader<'a>, ids: &mut dyn Ids) -> Result<Command<'a>, StreamError> {
    Ok(match code {
${decodes.join('\n')}
        _ => return Err(StreamError::new(format!("unknown op {code}"))),
    })
}

impl Command<'_> {
    /// The command as the round-trip test compares it: enum values as strings, absent as null.
    pub fn to_json(&self) -> serde_json::Value {
        match self {
${json.join('\n')}
        }
    }
}
`;
}

/** Outputs keyed by repository path. */
export async function webgpuStream() {
  const stream = await readStream();
  validate(stream);
  return {
    'packages/lingxia-view/src/runtime/webgpu/generated/stream.js': js(stream),
    'crates/lingxia-view/src/webgpu/generated.rs': rust(stream),
  };
}
