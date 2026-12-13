// WebGPU's error objects: what scopes resolve with, `uncapturederror` carries and async
// pipelines reject with, and a shader module's compilation messages.
import { Event, DOMException } from '../events.js';
import { INTERNAL } from './setlike.js';
import { dictionary, string } from './idl.js';

export class GPUError {
  #message;
  constructor(message) {
    if (new.target === GPUError) throw TypeError('Illegal constructor');
    this.#message = string(message, 'GPUError: message');
  }
  get message() { return this.#message; }
}
export class GPUValidationError extends GPUError { constructor(message) { super(message); } }
export class GPUOutOfMemoryError extends GPUError { constructor(message) { super(message); } }
export class GPUInternalError extends GPUError { constructor(message) { super(message); } }

/** An error as native reported it: `{ kind, message }`. */
export function gpuError({ kind, message }) {
  if (kind === 'out-of-memory') return new GPUOutOfMemoryError(message);
  if (kind === 'internal') return new GPUInternalError(message);
  return new GPUValidationError(message);
}

const REASONS = new Set(['validation', 'internal']);
export class GPUPipelineError extends DOMException {
  #reason;
  constructor(message = '', options) {
    // WebIDL converts every argument before the object exists.
    const text = string(message, 'GPUPipelineError: message');
    const init = dictionary(options, 'GPUPipelineError: options');
    if (init.reason === undefined) throw TypeError(`GPUPipelineError: 'reason' is required`);
    const reason = string(init.reason, 'GPUPipelineError: reason');
    if (!REASONS.has(reason)) throw TypeError(`GPUPipelineError: reason must be 'validation' or 'internal'`);
    super(text, 'GPUPipelineError');
    this.#reason = reason;
  }
  get reason() { return this.#reason; }
}

export class GPUUncapturedErrorEvent extends Event {
  #error;
  constructor(type, init) {
    super(type, init);
    if (!(init?.error instanceof GPUError)) throw TypeError('GPUUncapturedErrorEvent: error is required');
    this.#error = init.error;
  }
  get error() { return this.#error; }
}

export class GPUCompilationMessage {
  #m;
  constructor(token, message) {
    if (token !== INTERNAL) throw TypeError('Illegal constructor');
    this.#m = message;
  }
  get message() { return this.#m.message; }
  get type() { return this.#m.type; }
  get lineNum() { return this.#m.lineNum; }
  get linePos() { return this.#m.linePos; }
  get offset() { return this.#m.offset; }
  get length() { return this.#m.length; }
}

export class GPUCompilationInfo {
  #messages;
  constructor(token, messages) {
    if (token !== INTERNAL) throw TypeError('Illegal constructor');
    this.#messages = Object.freeze(messages.map(message => new GPUCompilationMessage(INTERNAL, message)));
  }
  get messages() { return this.#messages; }
}

export const errorInterfaces = { GPUError, GPUValidationError, GPUOutOfMemoryError, GPUInternalError, GPUPipelineError, GPUUncapturedErrorEvent, GPUCompilationInfo, GPUCompilationMessage };
