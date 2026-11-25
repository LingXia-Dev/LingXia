import type { LxResolvedScope, PluginAlias, ResolvedPlugin } from "@lingxia/types";

export * from "@lingxia/types";
export * from "@lingxia/types/page";

/**
 * The runtime API. Import it in Logic: `import { defineApp, definePage, lx } from '@lingxia/logic'`.
 * Inside an `lxplugin` project (`lxplugin.json`), resolves to `PluginLx`.
 * A View cannot use it; it calls an action that does.
 */
export declare const lx: LxResolvedScope;

/**
 * Loads a plugin declared under `"plugins"` in `lxapp.json` by its alias, downloading it on demand
 * on first call and returning its exported async API for the session.
 */
export declare function requirePlugin<Alias extends PluginAlias>(
  alias: Alias,
): Promise<ResolvedPlugin<Alias>>;

/** A component library's words, as `lingxia gen i18n` compiles them: `(args, formatter) => text` per key. */
export interface PackageWords {
  readonly source: string;
  readonly languages: Readonly<Record<string, Readonly<Record<string, (args: any, formatter: any) => unknown>>>>;
  formatter(tag: string): unknown;
}
/**
 * A component library's word `key` (`@jinshu.agent.edit`) in `language`, for Logic (an agent tool's
 * summary, a status line): the lxapp's own catalogue entry for the key in that language when it has
 * one, else the package's, else the package's source language.
 */
export declare function packageText(words: PackageWords, key: string, args: Readonly<Record<string, unknown>> | undefined, language: string): string;
