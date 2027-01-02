// `fetch` with `Headers`, `Request` and `Response`, wrapping the host's transport; `Blob`, `URL` and the encoders are rong's globals.
// Package paths resolve from the package root, as `location.href` names it; `data:` and `blob:` URLs resolve here.
import { AbortController } from './abort.js';
import { bridgeError } from './errors.js';

/** The most one fetch reads, bytes; a larger body rejects. */
export const FETCH_BYTES = 64 << 20;

const bytesOf = part => {
  if (part instanceof ArrayBuffer) return new Uint8Array(part.slice(0));
  if (ArrayBuffer.isView(part)) return new Uint8Array(part.buffer.slice(part.byteOffset, part.byteOffset + part.byteLength));
  return new TextEncoder().encode(String(part));
};

export class Headers {
  #map = new Map();
  constructor(init) {
    if (init == null) return;
    const pairs = init instanceof Headers ? [...init] : typeof init[Symbol.iterator] === 'function' ? init : Object.entries(init);
    for (const pair of pairs) {
      const [name, value, extra] = [...pair];
      if (extra !== undefined || value === undefined) throw TypeError('Headers: each header is a [name, value] pair');
      this.append(name, value);
    }
  }
  #name(name) {
    name = String(name).toLowerCase();
    if (!/^[!#$%&'*+.^_`|~0-9a-z-]+$/.test(name)) throw TypeError(`Headers: invalid header name ${JSON.stringify(name)}`);
    return name;
  }
  append(name, value) {
    const key = this.#name(name), text = String(value).trim();
    this.#map.set(key, this.#map.has(key) ? `${this.#map.get(key)}, ${text}` : text);
  }
  set(name, value) { this.#map.set(this.#name(name), String(value).trim()); }
  get(name) { return this.#map.get(this.#name(name)) ?? null; }
  has(name) { return this.#map.has(this.#name(name)); }
  delete(name) { this.#map.delete(this.#name(name)); }
  forEach(callback, thisArg) { for (const [name, value] of this) callback.call(thisArg, value, name, this); }
  *entries() { yield* [...this.#map].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)); }
  *keys() { for (const [name] of this.entries()) yield name; }
  *values() { for (const [, value] of this.entries()) yield value; }
  [Symbol.iterator]() { return this.entries(); }
}
Object.defineProperty(Headers.prototype, Symbol.toStringTag, { value: 'Headers' });

// ---- package paths ----

const SCHEME = /^[a-z][a-z0-9+.-]*:/i;

/** The package root as a URL: `lx://lxapp/<appid>/`, or a plugin's. */
export const packageBase = () => {
  const base = globalThis.__lingxiaPackageBase;
  return typeof base === 'string' && base ? base : 'lx://lxapp/';
};

/**
 * `{ url, path }` for a package file: `url` absolute under the package base, `path` relative to
 * the root as the host reads it. A path climbing above the root or another URL answers null.
 */
export function packageFile(input) {
  const text = String(input);
  const base = packageBase();
  let rest;
  if (text.startsWith(base)) rest = text.slice(base.length);
  else if (SCHEME.test(text) || text.startsWith('//')) return null;
  else rest = text.replace(/^\/+/, '');
  rest = rest.replace(/[?#].*$/s, '');
  const segments = [];
  for (const segment of rest.split('/')) {
    if (segment === '' || segment === '.') continue;
    if (segment === '..') { if (!segments.length) return null; segments.pop(); continue; }
    let name;
    try { name = decodeURIComponent(segment); } catch { return null; }
    if (!name || name.includes('/') || name.includes('\\') || name.includes('\0')) return null;
    segments.push(name);
  }
  if (!segments.length) return null;
  return { url: base + segments.map(encodeURIComponent).join('/'), path: segments.join('/') };
}

const resolveUrl = input => packageFile(input)?.url ?? String(input);

/** `location`: the package root, as a worker's `WorkerLocation` names its script's URL. */
export const location = Object.freeze({
  get href() { return packageBase(); },
  get protocol() { return /^[^:]*:/.exec(packageBase())[0]; },
  get host() { return /^[^:]*:\/\/([^/]*)/.exec(packageBase())?.[1] ?? ''; },
  get hostname() { return this.host; },
  get port() { return ''; },
  get pathname() { return packageBase().replace(/^[^:]*:\/\/[^/]*/, ''); },
  get search() { return ''; },
  get hash() { return ''; },
  // Not a special scheme, so an opaque origin, as browsers give one.
  get origin() { return 'null'; },
  toString() { return packageBase(); },
});

// ---- object URLs ----

/** The page's `blob:` URLs; the page's context holds them, so closing the page drops them. */
const objectUrls = new Map();
let nextObjectUrl = 0;

/** The standard `URL.createObjectURL`: a `blob:` URL that `fetch` resolves until revoked. */
export function createObjectURL(blob) {
  if (!(blob instanceof Blob)) throw TypeError('URL.createObjectURL takes a Blob');
  const salt = Math.floor(Math.random() * 0x100000000).toString(16).padStart(8, '0');
  const url = `blob:null/${salt}-${(++nextObjectUrl).toString(16).padStart(8, '0')}`;
  objectUrls.set(url, blob);
  return url;
}

/** The standard `URL.revokeObjectURL`. */
export function revokeObjectURL(url) {
  objectUrls.delete(String(url));
}

// ---- Request and Response ----

export class Request {
  #url; #method; #headers; #signal; #credentials; #mode; #cache;
  constructor(input, init = {}) {
    const from = input instanceof Request ? input : null;
    this.#url = from ? from.url : resolveUrl(input);
    this.#method = String(init.method ?? from?.method ?? 'GET').toUpperCase();
    if (init.body != null && (this.#method === 'GET' || this.#method === 'HEAD')) throw TypeError('Request: a GET or HEAD request has no body');
    this.#headers = new Headers(init.headers ?? from?.headers);
    this.#signal = init.signal ?? from?.signal ?? new AbortController().signal;
    this.#credentials = init.credentials ?? from?.credentials ?? 'same-origin';
    this.#mode = init.mode ?? from?.mode ?? 'cors';
    this.#cache = init.cache ?? from?.cache ?? 'default';
  }
  get url() { return this.#url; }
  get method() { return this.#method; }
  get headers() { return this.#headers; }
  get signal() { return this.#signal; }
  get credentials() { return this.#credentials; }
  get mode() { return this.#mode; }
  get cache() { return this.#cache; }
  clone() { return new Request(this); }
}
Object.defineProperty(Request.prototype, Symbol.toStringTag, { value: 'Request' });

const TYPES = {
  png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', webp: 'image/webp', gif: 'image/gif', svg: 'image/svg+xml',
  json: 'application/json', glb: 'model/gltf-binary', gltf: 'model/gltf+json', txt: 'text/plain', xml: 'application/xml',
  bin: 'application/octet-stream', ttf: 'font/ttf', otf: 'font/otf', woff: 'font/woff', woff2: 'font/woff2',
  mp3: 'audio/mpeg', wav: 'audio/wav', ogg: 'audio/ogg', fnt: 'text/plain', atlas: 'text/plain',
};
const typeOf = path => TYPES[/\.([a-z0-9]+)(?:[?#].*)?$/is.exec(path)?.[1].toLowerCase()] ?? '';

// Where a fetched response came from; only this module sets it.
const ARRIVED = Symbol('arrived');

export class Response {
  // Bytes, or a Blob read when the body is.
  #body; #status; #statusText; #headers; #url = ''; #used = false;
  constructor(body = null, init = {}) {
    this.#status = init.status ?? 200;
    if (!Number.isInteger(this.#status) || this.#status < 200 || this.#status > 599) throw RangeError(`Response: status ${init.status} is out of range`);
    this.#statusText = String(init.statusText ?? '');
    this.#headers = new Headers(init.headers);
    // A fetched body is its own already; anything else is copied, as the standard does.
    const from = init[ARRIVED];
    this.#body = from ? from.body : body == null || body instanceof Blob ? body : bytesOf(body);
    if (body instanceof Blob && body.type && !this.#headers.has('content-type')) this.#headers.set('content-type', body.type);
    else if (typeof body === 'string' && !this.#headers.has('content-type')) this.#headers.set('content-type', 'text/plain;charset=UTF-8');
    if (from) this.#url = from.url;
  }
  get ok() { return this.#status >= 200 && this.#status < 300; }
  get status() { return this.#status; }
  get statusText() { return this.#statusText; }
  get headers() { return this.#headers; }
  get url() { return this.#url; }
  get type() { return this.#url ? 'basic' : 'default'; }
  get redirected() { return false; }
  /** No stream: the body arrived whole. */
  get body() { return null; }
  get bodyUsed() { return this.#used; }
  async #take() {
    if (this.#used) throw TypeError('Response: the body was already read');
    this.#used = true;
    const body = this.#body;
    if (body instanceof Blob) return new Uint8Array(await body.arrayBuffer());
    return body ?? new Uint8Array(0);
  }
  arrayBuffer() { return this.#take().then(bytes => bytes.slice().buffer); }
  bytes() { return this.#take().then(bytes => bytes.slice()); }
  text() { return this.#take().then(bytes => new TextDecoder().decode(bytes)); }
  json() { return this.text().then(JSON.parse); }
  blob() { return this.#take().then(bytes => new Blob([bytes], { type: this.#headers.get('content-type') ?? '' })); }
  clone() {
    if (this.#used) throw TypeError('Response: the body was already read');
    return new Response(null, { status: this.#status, statusText: this.#statusText, headers: this.#headers, [ARRIVED]: { body: this.#body, url: this.#url } });
  }
}
Object.defineProperty(Response.prototype, Symbol.toStringTag, { value: 'Response' });

function arrived(body, status, statusText, url, type, size = body?.length) {
  const headers = new Headers();
  if (type) headers.set('content-type', type);
  if (size != null) headers.set('content-length', String(size));
  return new Response(null, { status, statusText, headers, [ARRIVED]: { body, url } });
}

// ---- data: URLs ----

function percentBytes(text) {
  const out = [];
  const encoder = new TextEncoder();
  for (let i = 0; i < text.length; i++) {
    const hex = text[i] === '%' && /^[0-9a-f]{2}$/i.test(text.slice(i + 1, i + 3)) ? text.slice(i + 1, i + 3) : null;
    if (hex) { out.push(parseInt(hex, 16)); i += 2; } else out.push(...encoder.encode(text[i]));
  }
  return new Uint8Array(out);
}

function base64Bytes(text) {
  let binary;
  try { binary = atob(text); } catch { return null; }
  const out = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) out[i] = binary.charCodeAt(i);
  return out;
}

function dataResponse(url) {
  const comma = url.indexOf(',');
  if (comma < 0) return null;
  const meta = url.slice(5, comma).split(';').map(part => part.trim());
  const encoded = meta[meta.length - 1].toLowerCase() === 'base64';
  if (encoded) meta.pop();
  const body = url.slice(comma + 1).replace(/#.*$/s, '');
  const bytes = encoded ? base64Bytes(decodeURIComponentSafe(body)) : percentBytes(body);
  if (!bytes) return null;
  const type = meta[0] ? meta.join(';').toLowerCase() : 'text/plain;charset=us-ascii';
  return arrived(bytes, 200, 'OK', url, type);
}
const decodeURIComponentSafe = text => { try { return decodeURIComponent(text); } catch { return text; } };

// ---- fetch ----

/** Fetches on their way, by the id native gave: settled once, from `fetchDone`. */
const fetching = new Map();

const networkError = message => TypeError(`fetch: ${message}`);

/** What the host reads for `url`: a package path, or an http(s) or `lx://` URL as given. */
function hostSource(url) {
  const file = packageFile(url);
  if (file) return { source: file.path, url: file.url };
  if (/^(https?|lx):\/\//i.test(url)) return { source: url, url };
  return null;
}

const FOR_DATA = 'a View page fetches resources; fetch data in Logic and read it with useRead or useAction';

/** Refuses what this `fetch` would not send, rather than leaving it out unsaid. */
function refuseUnsent(request) {
  if (request.method !== 'GET' && request.method !== 'HEAD') throw networkError(`${request.method} is not supported: ${FOR_DATA}`);
  for (const [name] of request.headers) {
    if (name !== 'accept') throw networkError(`the ${name} header is never sent: ${FOR_DATA}`);
  }
  if (request.credentials === 'include') throw networkError(`credentials are never sent: ${FOR_DATA}`);
}

/**
 * The standard `fetch` for reading resources, GET and HEAD: a package file (a path from the
 * package root, or a URL under `location.href`), an http(s) URL the app's network policy allows,
 * a managed `lx://` URI, or a `data:` or `blob:` URL. It sends no headers but `Accept` and no
 * credentials, and rejects a request that asks for them. A body over `FETCH_BYTES` rejects; a
 * missing file answers 404; an http(s) response keeps its status and type.
 */
export function fetch(input, init) {
  return new Promise((resolve, reject) => {
    const request = new Request(input, init);
    refuseUnsent(request);
    const { signal } = request;
    signal.throwIfAborted();
    const url = request.url, head = request.method === 'HEAD';
    if (/^data:/i.test(url)) {
      const response = dataResponse(url);
      if (!response) throw networkError('the data: URL is malformed');
      return resolve(response);
    }
    if (/^blob:/i.test(url)) {
      const blob = objectUrls.get(url.replace(/#.*$/s, ''));
      if (!blob) throw networkError(`${url} is not a live object URL of this page`);
      return resolve(arrived(head ? null : blob, 200, 'OK', url, blob.type, blob.size));
    }
    const target = hostSource(url);
    if (!target) throw networkError(`${url} cannot be fetched; View pages fetch package files, http(s) and lx:// URLs, and data: and blob: URLs`);
    const ask = globalThis.__lingxiaFetch;
    if (typeof ask !== 'function') throw networkError('fetching needs the native renderer');
    const id = ask(target.source, head);
    const abort = () => { fetching.delete(id); reject(signal.reason); };
    signal.addEventListener('abort', abort, { once: true });
    fetching.set(id, { resolve, reject, target, head, done: () => signal.removeEventListener('abort', abort) });
  });
}

/**
 * Native: fetch `id` arrived (take its bytes now) with its `status` and `contentType` when the
 * shell knows them, or failed with `error`, `{ code, message }`: `code` is `not-found`,
 * `too-large`, `network`, `refused` or `E_PERMISSION_DENIED`.
 */
export function fetchDone(id, error, status, contentType) {
  const wait = fetching.get(id);
  fetching.delete(id);
  if (!wait) return;
  wait.done();
  const { url, source } = wait.target;
  if (error != null) {
    if (error.code === 'not-found') return wait.resolve(arrived(null, 404, 'Not Found', url, ''));
    if (error.code === 'too-large') return wait.reject(networkError(`${url} is larger than ${FETCH_BYTES >> 20} MiB, the most one fetch reads`));
    globalThis.__lingxiaWarn?.(`fetch: ${url} failed: ${error.message}`);
    const failure = networkError(`${url}: ${error.code === 'network' ? 'network error' : 'refused'}: ${error.message}`);
    if (error.code === 'E_PERMISSION_DENIED') failure.cause = bridgeError(error.code, error.message);
    return wait.reject(failure);
  }
  const buffer = globalThis.__lingxiaTakeBytes?.(id);
  if (!(buffer instanceof ArrayBuffer)) return wait.reject(networkError(`${url} arrived but could not be read`));
  const code = Number.isInteger(status) && status >= 200 && status <= 599 ? status : 200;
  const type = typeof contentType === 'string' && contentType ? contentType : typeOf(source);
  wait.resolve(arrived(wait.head ? null : new Uint8Array(buffer), code, code === 200 ? 'OK' : '', url, type, buffer.byteLength));
}
