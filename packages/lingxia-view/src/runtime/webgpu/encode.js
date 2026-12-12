// A device's command stream: u32 words and a byte arena, crossing to native in one call per
// flush. The hot path allocates nothing: words and arena grow by doubling and are reused.
import { T, DICTS, UNIONS, OP_BITS, ENUM_INDEX, KIND } from './generated/stream.js';
import { u32, i32, u64, float, double, string, enumIndex, clampU16, F64, F64W } from './encode-support.js';
import { typeError } from './idl.js';

/** The id an object of another device encodes as: native reports a validation error for it. */
export const FOREIGN = 0xffffffff;

const WORDS = 4096, ARENA = 16384;
// Typed-array views of the arena, per element type, so a copy needs no view of its own.
const ELEMENT_TYPES = ['Uint8Array', 'Int8Array', 'Uint8ClampedArray', 'Uint16Array', 'Int16Array', 'Uint32Array', 'Int32Array',
  'Float32Array', 'Float64Array', 'BigInt64Array', 'BigUint64Array', 'Float16Array'].filter(name => typeof globalThis[name] === 'function');
// Byte views of ArrayBuffers handed to `bytes()`, made once per buffer.
const byteViews = new WeakMap();
const isArray = Array.isArray, isView = ArrayBuffer.isView;

// Plain methods, not #private: esbuild lowers #private to WeakSet helpers at our ES2020 target.
export class Stream {
  /**
   * `alloc(which, bytes)` answers memory native shares (0 words, 1 arena), or nothing: then the
   * stream keeps its own and passes it at each flush.
   */
  constructor(onFirst, alloc) {
    this.onFirst = onFirst;
    this.alloc = alloc;
    /** Whether native reads words and arena in place, from memory it shares. */
    this.shared = false;
    this.length = 0;
    this.arenaLength = 0;
    this.arenaMark = 0;
    /** Member names of the value being converted, for error messages. */
    this.path = [];
    this.rangeStart = 0;
    this.rangeCount = -1;
    const words = alloc?.(0, WORDS * 4), arena = words && alloc?.(1, ARENA);
    this.shared = !!(words && arena);
    this._words(this.shared ? new Uint32Array(words) : new Uint32Array(WORDS));
    this._arena(this.shared ? new Uint8Array(arena) : new Uint8Array(ARENA));
  }

  // Memory of `bytes` for `which`: shared with native when the stream is, else its own.
  _memory(which, bytes) {
    if (this.shared) {
      const memory = this.alloc(which, bytes);
      if (memory) return memory;
      // Native shares no more: the stream keeps its own memory from here and passes it at each flush.
      this._unshare();
    }
    return new ArrayBuffer(bytes);
  }

  _unshare() {
    this.shared = false;
    const words = new Uint32Array(this.capacity);
    words.set(this.words.subarray(0, this.length));
    this._words(words);
    const arena = new Uint8Array(this.arena.length);
    arena.set(this.arena.subarray(0, this.arenaLength));
    this._arena(arena);
  }

  _words(words) {
    this.words = words;
    // Held as a number: interpreted JavaScriptCore reads a typed array's length uncached.
    this.capacity = words.length;
    this.f32 = new Float32Array(words.buffer);
    this.wordBytes = new Uint8Array(words.buffer);
  }

  _arena(arena) {
    this.arena = arena;
    this.views = {};
    for (const name of ELEMENT_TYPES) this.views[name] = new globalThis[name](arena.buffer, 0, arena.byteLength / globalThis[name].BYTES_PER_ELEMENT >>> 0);
    // The last buffer source's constructor, the arena view it copies through (null: by bytes) and its element size.
    this.lastType = DataView;
    this.lastView = null;
    this.lastSize = 1;
  }

  /** Room for `k` more words past `length`. */
  reserve(k) {
    const need = this.length + k;
    if (need <= this.capacity) return;
    let size = this.capacity * 2;
    while (size < need) size *= 2;
    const words = new Uint32Array(this._memory(0, size * 4));
    words.set(this.words.subarray(0, this.length));
    this._words(words);
  }

  begin(most) {
    this.reserve(most);
    this.arenaMark = this.arenaLength;
    this.path.length = 0;
    return this.length;
  }

  end(start, n, code) {
    this.words[start] = code | ((n - start) << OP_BITS);
    this.length = n;
    // The stream was empty at this command's start: it now has something to send.
    if (start === 0) this.onFirst?.();
  }

  rollback(start) {
    this.length = start;
    this.arenaLength = this.arenaMark;
    // A source range belongs to the command that set it.
    this.rangeStart = 0;
    this.rangeCount = -1;
  }

  /** Empties the stream after its words crossed. */
  clear() {
    this.length = 0;
    this.arenaLength = 0;
  }

  _arenaReserve(bytes) {
    const offset = (this.arenaLength + 7) & ~7;
    const need = offset + bytes;
    if (need > this.arena.length) {
      let size = this.arena.length * 2;
      while (size < need) size *= 2;
      const arena = new Uint8Array(this._memory(1, size));
      arena.set(this.arena.subarray(0, this.arenaLength));
      this._arena(arena);
    }
    this.arenaLength = need;
    return offset;
  }

  _span(offset, length) {
    let n = this.length;
    if (n + 2 > this.capacity) this.reserve(2);
    const a = this.words;
    a[n++] = offset;
    a[n++] = length;
    this.length = n;
  }

  /** A string as UTF-8 in the arena: two words, offset and byte length. */
  str(text) {
    const count = text.length;
    if (count === 0) { this._span(0, 0); return; }
    const offset = this._arenaReserve(count * 3);
    const arena = this.arena;
    let at = offset;
    for (let i = 0; i < count; i++) {
      let c = text.charCodeAt(i);
      if (c < 0x80) { arena[at++] = c; continue; }
      if (c < 0x800) { arena[at++] = 0xc0 | (c >> 6); arena[at++] = 0x80 | (c & 63); continue; }
      if (c >= 0xd800 && c < 0xe000) {
        const next = i + 1 < count ? text.charCodeAt(i + 1) : 0;
        // A lone surrogate becomes U+FFFD, as USVString conversion does.
        if (c < 0xdc00 && next >= 0xdc00 && next < 0xe000) {
          c = 0x10000 + ((c - 0xd800) << 10) + (next - 0xdc00);
          i++;
          arena[at++] = 0xf0 | (c >> 18); arena[at++] = 0x80 | ((c >> 12) & 63);
          arena[at++] = 0x80 | ((c >> 6) & 63); arena[at++] = 0x80 | (c & 63);
          continue;
        }
        c = 0xfffd;
      }
      arena[at++] = 0xe0 | (c >> 12); arena[at++] = 0x80 | ((c >> 6) & 63); arena[at++] = 0x80 | (c & 63);
    }
    this.arenaLength = at;
    this._span(offset, at - offset);
  }

  /** The element range of the next `bytes()`, in the source's own elements. */
  range(start, count) {
    this.rangeStart = start;
    this.rangeCount = count;
  }

  /** Copies a buffer source (or the range set by `range()`) into the arena: two words. */
  bytes(data, what) {
    const start = this.rangeStart, count = this.rangeCount;
    this.rangeStart = 0; this.rangeCount = -1;
    let source, from, length;
    if (isView(data)) {
      // Interpreted JavaScriptCore reads a typed array's properties uncached: the view and element
      // size are kept for the last constructor seen, and each property is read once.
      const type = data.constructor;
      let view = this.lastView, size = this.lastSize;
      if (type !== this.lastType) {
        view = data instanceof DataView ? null : this.views[type?.name] ?? this.views.Uint8Array;
        size = view === null ? 1 : data.BYTES_PER_ELEMENT;
        this.lastType = type; this.lastView = view; this.lastSize = size;
      }
      const total = view === null ? undefined : data.length;
      if (total === undefined) {
        source = this._byteView(data.buffer);
        from = data.byteOffset + start;
        length = count < 0 ? data.byteLength - start : count;
      } else {
        // A typed array copies through the arena's view of its own element type.
        const elements = count < 0 ? total - start : count;
        const offset = this._arenaReserve(elements * size);
        // A grown arena has new views.
        if (this.lastType !== type) { view = this.views[type?.name] ?? this.views.Uint8Array; this.lastType = type; this.lastView = view; this.lastSize = size; }
        if (view === this.views.Uint8Array && size !== 1) {
          this.arena.set(new Uint8Array(data.buffer, data.byteOffset + start * size, elements * size), offset);
        } else if (start === 0 && elements === total) {
          view.set(data, offset / size);
        } else if (elements <= 64) {
          for (let i = 0, at = offset / size; i < elements; i++) view[at + i] = data[start + i];
        } else {
          view.set(data.subarray(start, start + elements), offset / size);
        }
        this._span(offset, elements * size);
        return;
      }
    } else if (data instanceof ArrayBuffer || (typeof SharedArrayBuffer === 'function' && data instanceof SharedArrayBuffer)) {
      source = this._byteView(data);
      from = start;
      length = count < 0 ? data.byteLength - start : count;
    } else {
      throw typeError(`${what}: expected an ArrayBuffer or a view of one`);
    }
    const offset = this._arenaReserve(length);
    if (length <= 64) for (let i = 0; i < length; i++) this.arena[offset + i] = source[from + i];
    else this.arena.set(source.subarray(from, from + length), offset);
    this._span(offset, length);
  }

  _byteView(buffer) {
    let view = byteViews.get(buffer);
    if (!view || view.byteLength !== buffer.byteLength) byteViews.set(buffer, view = new Uint8Array(buffer));
    return view;
  }

  _word(value) {
    this.reserve(1);
    this.words[this.length++] = value;
  }

  /** Where the value being converted sits, for an error message. */
  where(what) {
    return this.path.length ? `${what}.${this.path.join('.')}` : what;
  }

  /**
   * Converts `v` to the table type `type` and writes it: the walker for dictionaries, unions and
   * lists. `ctx.resolve(object, mask, nullable)` answers an object's id.
   */
  value(type, v, what, ctx) {
    switch (type[0]) {
      case T.u32: this._word(u32(v, this.where(what))); return;
      case T.u16c: this._word(clampU16(v)); return;
      case T.i32: this._word(i32(v, this.where(what))); return;
      case T.bool: this._word(v ? 1 : 0); return;
      case T.f32: this.reserve(1); this.f32[this.length++] = float(v, this.where(what)); return;
      case T.u64: { const x = u64(v, this.where(what)); this.reserve(2); this.words[this.length++] = x >>> 0; this.words[this.length++] = (x / 4294967296) >>> 0; return; }
      case T.f64: F64[0] = double(v, this.where(what)); this.reserve(2); this.words[this.length++] = F64W[0]; this.words[this.length++] = F64W[1]; return;
      case T.enum: this._word(enumIndex(ENUM_INDEX[type[1]], v, this.where(what))); return;
      case T.str: this.str(string(v, this.where(what))); return;
      case T.id: this._word(ctx.resolve(v, type[1], type[2] === 1, this.where(what))); return;
      case T.opt:
        if (v === undefined) { this._word(0); return; }
        this._word(1);
        this.value(type[1], v, what, ctx);
        return;
      case T.list: {
        const items = isArray(v) ? v : this._sequence(v, what);
        const count = items.length;
        this._word(count);
        for (let i = 0; i < count; i++) {
          this.path.push(i);
          this.value(type[1], items[i], what, ctx);
          this.path.pop();
        }
        return;
      }
      case T.record: {
        if (v === null || typeof v !== 'object') { if (v === undefined) { this._word(0); return; } throw typeError(`${this.where(what)}: a record must be an object`); }
        const keys = Object.keys(v);
        this._word(keys.length);
        for (const key of keys) {
          this.str(key);
          this.path.push(key);
          this.value(type[1], v[key], what, ctx);
          this.path.pop();
        }
        return;
      }
      case T.dict: {
        if (v === null || v === undefined) v = EMPTY;
        else if (typeof v !== 'object' && typeof v !== 'function') throw typeError(`${this.where(what)}: a dictionary must be an object`);
        const members = DICTS[type[1]][1];
        for (let i = 0; i < members.length; i++) {
          const member = members[i];
          const name = member[0], mode = member[2];
          let x = v[name];
          this.path.push(name);
          if (x === undefined) {
            if (mode === 0) throw typeError(`${this.where(what)} is required`);
            if (mode === 2) { this._word(0); this.path.pop(); continue; }
            x = member[3];
          } else if (mode === 2) this._word(1);
          this.value(member[1], x, what, ctx);
          this.path.pop();
        }
        return;
      }
      case T.union: this._union(UNIONS[type[1]], type[2], v, what, ctx); return;
    }
    throw typeError(`${this.where(what)}: type ${type[0]} cannot be written here`);
  }

  _sequence(v, what) {
    if (v === null || (typeof v !== 'object' && typeof v !== 'function') || typeof v[Symbol.iterator] !== 'function')
      throw typeError(`${this.where(what)}: a sequence must be iterable`);
    return Array.from(v);
  }

  // Unions arrive in either IDL form and cross in one.
  _union(name, wire, v, what, ctx) {
    const sequence = v !== null && typeof v === 'object' && (isArray(v) || typeof v[Symbol.iterator] === 'function');
    switch (name) {
      case 'Extent3D': {
        if (!sequence) { this.value(wire, v, what, ctx); return; }
        const items = isArray(v) ? v : Array.from(v);
        // Spec L17227: a GPUExtent3D sequence holds 1 to 3 values.
        if (items.length < 1 || items.length > 3) throw typeError(`${this.where(what)}: a GPUExtent3D sequence holds 1 to 3 values, not ${items.length}`);
        this._word(u32(items[0], this.where(what)));
        this._word(items.length > 1 ? u32(items[1], this.where(what)) : 1);
        this._word(items.length > 2 ? u32(items[2], this.where(what)) : 1);
        return;
      }
      case 'Origin3D': {
        if (!sequence) { this.value(wire, v, what, ctx); return; }
        const items = isArray(v) ? v : Array.from(v);
        // Spec L17174: a GPUOrigin3D sequence holds at most 3 values.
        if (items.length > 3) throw typeError(`${this.where(what)}: a GPUOrigin3D sequence holds at most 3 values, not ${items.length}`);
        for (let i = 0; i < 3; i++) this._word(i < items.length ? u32(items[i], this.where(what)) : 0);
        return;
      }
      case 'Color': {
        if (!sequence) { this.value(wire, v, what, ctx); return; }
        const items = isArray(v) ? v : Array.from(v);
        // Spec L17106: a GPUColor sequence holds exactly 4 values.
        if (items.length !== 4) throw typeError(`${this.where(what)}: a GPUColor sequence holds 4 values, not ${items.length}`);
        for (let i = 0; i < 4; i++) this.value(F64_TYPE, items[i], what, ctx);
        return;
      }
      case 'BindingResource': {
        if (ctx.isObject(v)) {
          this._word(ctx.resolve(v, BINDABLE, false, this.where(what)));
          this._word(0); this._word(0);
          this._word(0);
          return;
        }
        if (v === null || typeof v !== 'object') throw typeError(`${this.where(what)}: a binding resource is a GPUSampler, GPUTextureView, GPUTexture, GPUBuffer or GPUBufferBinding`);
        if (v.buffer === undefined) throw typeError(`${this.where(what)}.buffer is required`);
        this.path.push('buffer');
        this._word(ctx.resolve(v.buffer, BUFFER, false, this.where(what)));
        this.path.pop();
        this.value(U64_TYPE, v.offset === undefined ? 0 : v.offset, what, ctx);
        this.value(OPT_U64_TYPE, v.size, what, ctx);
        return;
      }
      case 'Layout': {
        if (v === 'auto') { this._word(0); return; }
        if (typeof v === 'string') throw typeError(`${this.where(what)}: '${v}' is neither a GPUPipelineLayout nor 'auto'`);
        this.value(wire, v, what, ctx);
        return;
      }
    }
    throw typeError(`${this.where(what)}: unknown union ${name}`);
  }
}

const EMPTY = Object.freeze({});
const F64_TYPE = [T.f64], U64_TYPE = [T.u64], OPT_U64_TYPE = [T.opt, [T.u64]];
const BINDABLE = (1 << KIND.sampler) | (1 << KIND.textureView) | (1 << KIND.texture) | (1 << KIND.buffer);
const BUFFER = 1 << KIND.buffer;
