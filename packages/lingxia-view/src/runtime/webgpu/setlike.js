// `readonly setlike<DOMString>` interfaces: `GPUSupportedFeatures` and `WGSLLanguageFeatures`.
export const INTERNAL = Symbol('internal');

function setlike(name) {
  const Class = class {
    #set;
    constructor(token, values) {
      if (token !== INTERNAL) throw TypeError('Illegal constructor');
      this.#set = new Set(values);
    }
    has(value) { return this.#set.has(String(value)); }
    get size() { return this.#set.size; }
    entries() { return this.#set.entries(); }
    keys() { return this.#set.values(); }
    values() { return this.#set.values(); }
    forEach(callback, thisArg) {
      if (typeof callback !== 'function') throw TypeError(`${name}.forEach: the callback is not a function`);
      for (const value of this.#set) callback.call(thisArg, value, value, this);
    }
    [Symbol.iterator]() { return this.#set.values(); }
    get [Symbol.toStringTag]() { return name; }
  };
  Object.defineProperty(Class, 'name', { value: name });
  return Class;
}

export const GPUSupportedFeatures = setlike('GPUSupportedFeatures');
export const WGSLLanguageFeatures = setlike('WGSLLanguageFeatures');
