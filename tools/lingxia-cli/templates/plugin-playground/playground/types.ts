import type { NativePluginOpenOptions, NativePluginPlacement } from '@lingxia/logic/automation';

export type Scenario =
  | { name: string; page: string; params?: NativePluginOpenOptions['params']; placement?: NativePluginPlacement }
  | { name: string; call: string; args?: unknown[] };

/** What `lingxia dev` read from the plugin project. */
export interface PlaygroundManifest {
  plugin: { id: string; version: string; languages: string[] };
  /** Page names, entry first. */
  pages: string[];
  /** The members `lxplugin.ts` exports. */
  exports: string[];
  /** `playground.json` scenarios, validated. */
  scenarios: Scenario[];
  /** The `lx` members `mocks/grants.ts` grants, or `null` without one. */
  grants: string[] | null;
}

/** How a run ended. */
export type Outcome =
  | { ok: true; value: unknown }
  | { ok: false; error: { code: string; message: string } };

/** One run as the page shows it. */
export interface RunEntry {
  id: number;
  label: string;
  detail: string;
  /** Local time it started, `HH:MM:SS`. */
  time: string;
  status: 'running' | 'ok' | 'canceled' | 'error';
  /** The value pretty-printed, the error, or while running a hint. */
  text: string;
}

/** The native-opened page while it is up. */
export interface OpenPage {
  page: string;
  placement: string;
}
