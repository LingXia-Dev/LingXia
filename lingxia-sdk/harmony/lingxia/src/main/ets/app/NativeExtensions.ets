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
 * not answered within its deadline fails `E_TIMEOUT`. Once the Rust side abandons the call,
 * answering is a no-op.
 */
export class NativeExtensionReply {
  private readonly callId: string;
  private answered: boolean = false;
  private cancelled: boolean = false;
  private cancelHandler: (() => void) | undefined = undefined;

  constructor(callId: string) {
    this.callId = callId;
  }

  /**
   * Runs `handler` on the UI thread, at most once, if the Rust side abandons this call
   * unanswered (its caller gone or past its deadline): dismiss what the call put up. A later
   * handler replaces an earlier one.
   */
  onCancel(handler: () => void): void {
    if (this.cancelled) {
      setTimeout(() => NativeExtensionReply.runHandler(this.callId, handler), 0);
    } else if (!this.answered) {
      this.cancelHandler = handler;
    }
  }

  /** The Rust side abandoned the call. */
  cancel(): void {
    if (this.answered) {
      return;
    }
    this.answered = true;
    this.cancelled = true;
    const handler = this.cancelHandler;
    this.cancelHandler = undefined;
    if (handler !== undefined) {
      NativeExtensionReply.runHandler(this.callId, handler);
    }
  }

  private static runHandler(callId: string, handler: () => void): void {
    try {
      handler();
    } catch (error) {
      LxLog.e(TAG, `cancel handler of call ${callId} threw: ${error}`);
    }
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
    NativeExtensions.forget(this.callId);
    return true;
  }
}

/** Routes calls from native extensions' Rust sides to their modules. */
export class NativeExtensions {
  private static modules: Map<string, NativeExtensionModule> = new Map();
  /** The reply of every delivered call neither answered nor cancelled. */
  private static open: Map<string, NativeExtensionReply> = new Map();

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
    NativeExtensions.open.set(callId, reply);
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

  /** Delivered from Rust on the UI thread, after the call it cancels. */
  static cancel(callId: string): void {
    const reply = NativeExtensions.open.get(callId);
    NativeExtensions.open.delete(callId);
    reply?.cancel();
  }

  static forget(callId: string): void {
    NativeExtensions.open.delete(callId);
  }
}
