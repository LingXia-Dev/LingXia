import type { LxAppDriver } from "@lingxia/types/automation";
import { errorText, type NetworkHost } from "./network.js";
import type { TestPlugin, TestPluginMock } from "./types.js";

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

export class PluginMockScope {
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
      throw new Error(`plugin mocks were not removed (${failed.join("; ")})`);
    }
  }
}

export function wrapPlugin(
  driver: () => LxAppDriver,
  host: NetworkHost,
  scope: PluginMockScope,
): TestPlugin {
  return {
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
