import liblingxia from 'liblingxia.so';
import { LxLog } from './LxLog';

const TAG = 'LingXia.NativeExtensions';

/**
 * The platform side of a native extension. Register it with `NativeExtensions.register` before
 * the first lxapp opens.
 */
export interface NativeExtensionModule {
  /** The extension id from its `Cargo.toml`. */
  readonly id: string;

  /**
   * Handles `method` with a JSON `payload`, on the UI thread: hand slow work to a worker.
   * Answer `reply` once.
   */
  call(method: string, payload: string, reply: NativeExtensionReply): void;
}

/**
 * The answer to one call from an extension's Rust side; only the first answer counts. A call
 * not answered within its deadline fails `E_TIMEOUT`.
 */
export class NativeExtensionReply {
  private readonly callId: string;
  private answered: boolean = false;

  constructor(callId: string) {
    this.callId = callId;
  }

  /** Answers with a JSON value. */
  resolve(json: string): void {
    if (this.first()) {
      liblingxia.nativeExtensionResolve(this.callId, json);
    }
  }

  /** Refuses with a `code` the Rust side matches on. */
  reject(code: string, message: string): void {
    if (this.first()) {
      liblingxia.nativeExtensionReject(this.callId, code, message);
    }
  }

  private first(): boolean {
    if (this.answered) {
      return false;
    }
    this.answered = true;
    return true;
  }
}

/** Routes calls from native extensions' Rust sides to their modules. */
export class NativeExtensions {
  private static modules: Map<string, NativeExtensionModule> = new Map();

  /** Registers `module` for its extension id; a second module for one id replaces the first. */
  static register(module: NativeExtensionModule): void {
    if (NativeExtensions.modules.has(module.id)) {
      LxLog.w(TAG, `native extension ${module.id} registered twice; the last module answers`);
    }
    NativeExtensions.modules.set(module.id, module);
  }

  /** Delivered from Rust on the UI thread. */
  static call(extension: string, method: string, payload: string, callId: string): void {
    const reply = new NativeExtensionReply(callId);
    const module = NativeExtensions.modules.get(extension);
    if (module === undefined) {
      reply.reject('E_NOT_SUPPORTED', `no platform module for native extension ${extension}`);
      return;
    }
    try {
      module.call(method, payload, reply);
    } catch (error) {
      reply.reject('E_INTERNAL', `${extension}.${method} threw: ${error}`);
    }
  }
}
