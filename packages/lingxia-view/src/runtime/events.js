// Event and EventTarget for engines that have neither: the engine's own are used when it has them.

const named = (name, message) => {
  if (typeof globalThis.DOMException === 'function') return new globalThis.DOMException(message, name);
  const error = Error(message);
  error.name = name;
  return error;
};
const warn = message => globalThis.__lingxiaWarn?.(`VIEW_HANDLER: ${message}`);

// The legacy codes `DOMException` keeps for the names that have one.
const legacyCodes = { IndexSizeError: 1, HierarchyRequestError: 3, WrongDocumentError: 4, InvalidCharacterError: 5, NoModificationAllowedError: 7,
  NotFoundError: 8, NotSupportedError: 9, InvalidStateError: 11, SyntaxError: 12, InvalidModificationError: 13, NamespaceError: 14,
  InvalidAccessError: 15, TypeMismatchError: 17, SecurityError: 18, NetworkError: 19, AbortError: 20, URLMismatchError: 21,
  QuotaExceededError: 22, TimeoutError: 23, InvalidNodeTypeError: 24, DataCloneError: 25 };

/** `DOMException` for engines without one: an `Error` told apart by `name`. */
export class FallbackDOMException extends Error {
  constructor(message = '', name = 'Error') {
    super(String(message));
    Object.defineProperty(this, 'name', { value: String(name), configurable: true, writable: true });
  }
  get code() { return legacyCodes[this.name] ?? 0; }
}

const eventSlots = new WeakMap();

export class FallbackEvent {
  constructor(type, init) {
    if (arguments.length === 0) throw TypeError("Event: the 'type' argument is required");
    const options = init ?? {};
    eventSlots.set(this, { target: null, currentTarget: null, canceled: false, stop: false, phase: 0 });
    Object.defineProperties(this, {
      type: { value: String(type), enumerable: true },
      bubbles: { value: !!options.bubbles, enumerable: true },
      cancelable: { value: !!options.cancelable, enumerable: true },
      composed: { value: !!options.composed, enumerable: true },
      timeStamp: { value: globalThis.performance?.now?.() ?? Date.now(), enumerable: true },
      isTrusted: { value: false, enumerable: true },
    });
  }
  get target() { return eventSlots.get(this)?.target ?? null; }
  get srcElement() { return this.target; }
  get currentTarget() { return eventSlots.get(this)?.currentTarget ?? null; }
  get eventPhase() { return eventSlots.get(this)?.phase ?? 0; }
  get defaultPrevented() { return !!eventSlots.get(this)?.canceled; }
  get returnValue() { return !this.defaultPrevented; }
  preventDefault() { const own = eventSlots.get(this); if (own && this.cancelable) own.canceled = true; }
  stopPropagation() {}
  stopImmediatePropagation() { const own = eventSlots.get(this); if (own) own.stop = true; }
  composedPath() { return this.currentTarget ? [this.currentTarget] : []; }
}
FallbackEvent.NONE = 0; FallbackEvent.CAPTURING_PHASE = 1; FallbackEvent.AT_TARGET = 2; FallbackEvent.BUBBLING_PHASE = 3;

const listenerSlots = new WeakMap();
const listenersOf = target => {
  let own = listenerSlots.get(target);
  if (!own) listenerSlots.set(target, own = []);
  return own;
};
const captureOf = options => typeof options === 'boolean' ? options : !!options?.capture;

export class FallbackEventTarget {
  addEventListener(type, callback, options) {
    if (callback == null) return;
    const settings = typeof options === 'object' && options !== null ? options : {};
    if (settings.signal?.aborted) return;
    const own = listenersOf(this);
    type = String(type);
    const capture = captureOf(options);
    if (own.some(e => e.type === type && e.callback === callback && e.capture === capture)) return;
    const entry = { type, callback, capture, once: !!settings.once, removed: false };
    own.push(entry);
    settings.signal?.addEventListener?.('abort', () => this.removeEventListener(type, callback, options));
  }

  removeEventListener(type, callback, options) {
    const own = listenersOf(this);
    type = String(type);
    const capture = captureOf(options);
    const at = own.findIndex(e => e.type === type && e.callback === callback && e.capture === capture);
    if (at >= 0) { own[at].removed = true; own.splice(at, 1); }
  }

  dispatchEvent(event) {
    const slot = eventSlots.get(event);
    if (!slot) throw TypeError("dispatchEvent: the argument is not an Event");
    if (slot.phase !== 0) throw named('InvalidStateError', 'The event is already being dispatched');
    Object.assign(slot, { target: this, currentTarget: this, phase: 2, stop: false });
    for (const entry of listenersOf(this).slice()) {
      if (entry.removed || entry.type !== event.type) continue;
      if (entry.once) this.removeEventListener(entry.type, entry.callback, entry.capture);
      const fn = entry.callback;
      try {
        if (typeof fn === 'function') fn.call(this, event);
        else if (typeof fn?.handleEvent === 'function') fn.handleEvent(event);
      } catch (error) {
        warn(`a ${event.type} listener threw: ${error?.stack ?? error}`);
      }
      if (slot.stop) break;
    }
    Object.assign(slot, { currentTarget: null, phase: 0 });
    return !slot.canceled;
  }
}

const handlers = new WeakMap();
/** Defines `on<type>` on `Class`: one listener, added at the first set, that calls the current handler. */
export function handlerProperty(Class, type) {
  Object.defineProperty(Class.prototype, `on${type}`, {
    configurable: true,
    enumerable: true,
    get() { return handlers.get(this)?.[type]?.callback ?? null; },
    set(fn) {
      let own = handlers.get(this);
      if (!own) handlers.set(this, own = {});
      const slot = own[type] ??= { callback: null, added: false };
      slot.callback = typeof fn === 'function' ? fn : null;
      if (slot.callback && !slot.added) {
        slot.added = true;
        this.addEventListener(type, event => slot.callback?.call(this, event));
      }
    },
  });
}

// Natives are used when the engine has them; ours otherwise.

const native = typeof globalThis.EventTarget === 'function' && typeof globalThis.Event === 'function';
const TargetClass = native ? globalThis.EventTarget : FallbackEventTarget;
const EventClass = native ? globalThis.Event : FallbackEvent;
export { TargetClass as EventTarget, EventClass as Event };
const DOMExceptionClass = typeof globalThis.DOMException === 'function' ? globalThis.DOMException : FallbackDOMException;
export { DOMExceptionClass as DOMException };
