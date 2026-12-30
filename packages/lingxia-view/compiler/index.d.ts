export interface OxcAstNode {
  readonly type: string;
  readonly start: number;
  readonly end: number;
}

export interface ParsedSourceFile extends OxcAstNode {
  readonly type: 'Program';
  readonly fileName: string;
  readonly text: string;
  readonly body: readonly OxcAstNode[];
  readonly isDeclarationFile: boolean;
  getLineAndCharacterOfPosition(offset: number): { line: number; character: number };
}

export interface AuditOptions {
  readonly appColors?: ReadonlySet<string>;
  readonly logic?: boolean;
}

export type InsertionRecord = readonly [position: number, length: number];
export type InsertionStage = InsertionRecord[];

export interface DiscoveredPage {
  name: string;
  path: string;
}

export interface PageActionCatalog {
  readonly __names: readonly string[];
  readonly __modes: Readonly<Record<string, 'call' | 'stream'>>;
}

export interface BuildPagesOptions {
  readonly dev?: boolean;
  readonly messages: string | null;
  readonly inputsRecord: string;
  readonly chunks?: boolean;
  /** Only for a target whose SDK supplies View runtime v1 (0.41+). */
  readonly sdkRuntime?: boolean;
  readonly looks?: Readonly<Record<string, Readonly<Record<string, string>>>> | null;
  readonly minify?: boolean;
  readonly languages?: readonly string[];
}

export interface UntracedClassPlace {
  location: string;
  expression: string;
  reason: string;
  built?: boolean;
}

export interface BuildPagesResult {
  warnings: string[];
  warm: boolean;
  analyzed: number;
  pages: readonly string[];
  inputs: Record<string, string[]>;
  untracedClasses: UntracedClassPlace[];
}

/** Whether intrinsic element `<tag>` accepts attribute `key`. */
export function acceptsProp(tag: string, key: string): boolean;

/** Returns a `VIEW_STYLE` diagnostic if style property `name` is unknown or rejected on `<tag>`. */
export function styleProblem(tag: string, name: string): string | undefined;

/** Collects static authoring diagnostics (`file:line:col: VIEW_*: ...`) in a single View module. */
export function audit(source: string, filename: string, options?: AuditOptions): string[];

/** Annotates JSX opening elements with `__loc` source locations for dev diagnostics. */
export function annotate(source: string, filename: string, label: string, log?: InsertionStage[]): string;

/** The keyed hook name called at `node`, or `undefined` if none. */
export function keyedHook(node: OxcAstNode): string | undefined;

/** Wraps keyed hook call sites in `__lxIn(key)` / `__lxOut(...)` frames. */
export function stampHooks(source: string, filename: string, log?: InsertionStage[]): string;

/** Emits dev hot-swap hook signature assignments (`__lxsig`, `__lxhooks`) for a parsed module. */
export function signHooks(file: ParsedSourceFile): string;

/** Stamps top-level components and module contexts with stable `__lxid` and `__lxVolatile` metadata. */
export function identify(source: string, filename: string, label: string): string;

/** Warns when an app `@theme` overrides a package token step alias (`var(--...)`) with a fixed literal. */
export function literalAliasHints(
  packageSheets: Iterable<string>,
  appSheets: Iterable<readonly [path: string, cssText: string]>,
  labelOf?: (path: string) => string,
): string[];

/** The first Web Audio member or class `text` calls that View's mixer lacks; feature tests do not count. */
export function missingAudioCall(text: string): string | undefined;

/** A page's Web Audio build problems: `inputs` are its bundled paths, `sources` its own files' text. */
export function audioProblems(page: string, inputs: readonly string[], sources?: readonly string[]): string[];

/** Discovers an lxapp or lxplugin's pages under `pages/` in runtime registration order (entry first). */
export function lxappPages(root: string, manifestName?: string): DiscoveredPage[];

/** Compiles GPU View pages into host-loadable bundles with static class, accessibility, and contract checks. */
export function buildPages(
  root: string,
  pages: readonly string[],
  output: string,
  catalogs: Readonly<Record<string, PageActionCatalog>> | undefined,
  options: BuildPagesOptions,
): Promise<BuildPagesResult>;
