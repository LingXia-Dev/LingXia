import type { LxAppDriver, NativePluginOpenOptions, NativePluginPageHandle, PluginDriver } from "@lingxia/logic/automation";
import { errorText, type NetworkHost } from "./network.js";
import type { TestNativePluginPage, TestPlugin, TestPluginMock, TestView } from "./types.js";

/** The view of page `instanceId` in lxapp `appId`. */
export type PageViewOf = (appId: string, instanceId: string) => TestView;

const ARROW_OR_FN = /^\s*(?:async\s*)?(?:function\b|\(|[A-Za-z_$][\w$]*\s*=>)/;

function handlerExpression(key: string, fn: unknown): string {
  if (typeof fn !== "function") {
    throw new TypeError(`t.app.plugin.mock handler '${key}' must be a function`);
  }
  const source = Function.prototype.toString.call(fn).trim();
  if (/\{\s*\[native code\]\s*\}\s*$/.test(source)) {
    throw new TypeError(
      `t.app.plugin.mock handler '${key}' cannot be a bound or native function; pass an inline function`,
    );
  }
  if (ARROW_OR_FN.test(source)) {
    return `(${source})`;
  }
  // Support object method shorthand: `{ async pay({ orderId }) { ... } }`
  return `({ ${source} })[${JSON.stringify(key)}]`;
}

/** What a spec installed through `t.app.plugin` (mocks, open native pages); reclaimed when it ends. */
export class PluginScope {
  private readonly installed = new Map<number, { label: string; clear: () => Promise<void> }>();
  private nextId = 0;

  track(label: string, clear: () => Promise<void>): number {
    const id = ++this.nextId;
    this.installed.set(id, { label, clear });
    return id;
  }

  untrack(id: number): void {
    this.installed.delete(id);
  }

  async reclaim(): Promise<void> {
    const failed: string[] = [];
    for (const [id, entry] of [...this.installed]) {
      try {
        await entry.clear();
        this.installed.delete(id);
      } catch (error) {
        const text = errorText(error);
        // If the app already closed or restarted, its in-memory plugin mocks are already gone.
        if (text.includes("E_INVALID_STATE") || text.includes("closed") || text.includes("not running")) {
          this.installed.delete(id);
          continue;
        }
        failed.push(`${entry.label}: ${text}`);
      }
    }
    if (failed.length > 0) {
      throw new Error(`plugin mocks or pages were not removed (${failed.join("; ")})`);
    }
  }
}

function openNative<Result>(
  plugins: () => PluginDriver,
  host: NetworkHost,
  scope: PluginScope,
  viewOf: PageViewOf,
  pluginId: string,
  options: NativePluginOpenOptions | undefined,
): TestNativePluginPage<Result> {
  if (typeof pluginId !== "string" || pluginId.trim() === "") {
    throw new TypeError("t.app.plugin.openNative(pluginId, options) requires a non-empty plugin id");
  }
  const id = pluginId.trim();
  const detail = options?.page ? `${id} ${options.page}` : id;
  let page: NativePluginPageHandle<Result> | undefined;
  let view: TestView | undefined;
  let closing = false;
  let tracked: number | undefined;
  const untrack = () => {
    if (tracked !== undefined) scope.untrack(tracked);
    tracked = undefined;
  };
  // Resolves once the page is gone, so teardown and a following open never see it.
  const closeRaw = async () => {
    closing = true;
    untrack();
    await page?.close();
  };
  const opened = host.act("plugin.openNative", detail, async () => {
    page = await plugins().openNative<Result>(id, options);
    // A `close()` made while it was opening closes it once this settles.
    if (!closing) tracked = scope.track(`native page ${detail}`, closeRaw);
  });
  const result = opened.then(() => page!.result);
  // A page that ended itself needs no closing at teardown. A spec may await only one of
  // `opened` and `result`; neither may then report an unhandled rejection.
  result.then(untrack, () => {});
  opened.catch(() => {});
  return {
    opened,
    get view() {
      if (!page) {
        throw new Error(`t.app.plugin.openNative(${JSON.stringify(id)}): await page.opened before reading page.view`);
      }
      return (view ??= viewOf(page.appId, page.instanceId));
    },
    result,
    close: () =>
      host.act("plugin.closeNative", detail, async () => {
        closing = true;
        try {
          await opened;
        } catch {
          return;
        }
        await closeRaw();
      }),
  };
}

export function wrapPlugin(
  driver: () => LxAppDriver,
  plugins: () => PluginDriver,
  host: NetworkHost,
  scope: PluginScope,
  viewOf: PageViewOf,
): TestPlugin {
  return {
    openNative: (pluginId, options) => openNative(plugins, host, scope, viewOf, pluginId, options),
    mock: (alias, handlers) => {
      if (typeof alias !== "string" || alias.trim() === "") {
        throw new TypeError("t.app.plugin.mock(alias, handlers) requires a non-empty alias string");
      }
      if (!handlers || typeof handlers !== "object" || Array.isArray(handlers)) {
        throw new TypeError("t.app.plugin.mock(alias, handlers) requires an object of handler functions");
      }
      const trimmedAlias = alias.trim();
      const entries = Object.entries(handlers);
      const assignments = entries.map(([key, fn]) => {
        const expr = handlerExpression(key, fn);
        return `  __m[${JSON.stringify(key)}] = (...__args) => Promise.resolve().then(() => (${expr})(...__args));`;
      });
      const installScript = [
        "(() => {",
        '  const __setMock = typeof __LX_SET_PLUGIN_MOCK__ === "function" ? __LX_SET_PLUGIN_MOCK__ : globalThis.__LX_SET_PLUGIN_MOCK__;',
        '  if (typeof __setMock !== "function") {',
        '    throw new Error("Plugin runtime is not initialized in this Logic context");',
        "  }",
        "  const __m = Object.create(null);",
        ...assignments,
        `  __setMock(${JSON.stringify(trimmedAlias)}, __m);`,
        "  return null;",
        "})()",
      ].join("\n");
      const removeScript = [
        "(() => {",
        '  const __setMock = typeof __LX_SET_PLUGIN_MOCK__ === "function" ? __LX_SET_PLUGIN_MOCK__ : globalThis.__LX_SET_PLUGIN_MOCK__;',
        '  if (typeof __setMock === "function") {',
        `    __setMock(${JSON.stringify(trimmedAlias)}, null);`,
        "  }",
        "  return null;",
        "})()",
      ].join("\n");

      return host.act("plugin.mock", trimmedAlias, async (): Promise<TestPluginMock> => {
        await driver().eval({ script: installScript });
        let removed = false;
        const clearRaw = async () => {
          if (removed) return;
          removed = true;
          await driver().eval({ script: removeScript });
        };
        const id = scope.track(trimmedAlias, clearRaw);
        return {
          remove: () =>
            host.act("plugin.unmock", trimmedAlias, async () => {
              scope.untrack(id);
              await clearRaw();
            }),
        };
      });
    },
  };
}
