import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import ts from 'typescript';
import { checkNames } from './check-prop-names.mjs';

const script = join(dirname(fileURLToPath(import.meta.url)), 'check-prop-names.mjs');

// One fixture package, one Program: each export below is the specimen for one check.
const files = {
  'src/child.ts': `export type Child = { readonly node: true } | string | null;`,
  'src/internal/state.ts': `/** Leaks through a named export. */
export interface GroupState { open: boolean }`,
  'context.d.ts': `export interface Context<T> { readonly defaultValue: T }
export declare function createContext<T>(value: T): Context<T>;`,
  'src/group.ts': `import { createContext } from '../context';
export interface PartState { attached: boolean }
export const PartContext = createContext<PartState | null>(null);`,
  'src/index.ts': `export type { GroupState } from './internal/state';
export { PartContext, type PartState } from './group';
export type { Child } from './child';
export * from './Widget';
export * from './Other';`,
  'src/Widget.ts': `import type { Child } from './child';
interface Hidden { value: string }
export type WidgetPlacement = 'top' | 'bottomEnd' | 'left' | 'centre';
export type WidgetArms = { lines: string } | { lines?: never };
export type WidgetStale = { a: string; gone?: never } | { a?: never };
export interface WidgetProps {
  /** Whether it is open. */
  isOpen?: boolean;
  /** @default false */
  hasMore?: boolean;
  /** @default false */
  isGone?: never;
  /** @default true */
  hasSpellCheck?: boolean;
  /** @default true */
  hasTitle?: boolean;
  title?: Child;
  /** @default true */
  hasCloseButton?: boolean;
  startContent?: Child;
  endContent?: string;
  // A colour in a comment is not a name.
  colour?: string;
  placement?: WidgetPlacement;
  onOpenChange?: (isOpen: boolean) => void;
  hidden?: Hidden;
  /** Wraps long lines. @default true */
  wrapped?: boolean;
  /** @default false */
  loop?: boolean;
  /** Plays muted. */
  muted?: boolean;
  /** Milliseconds before it opens. */
  openDelay?: number;
  closeDelayMs?: number;
  /** The clip's length, in seconds, as on a video element. */
  duration?: number;
  /** When it happened, in epoch ms. */
  time?: number;
  valueMin?: number;
  minValue?: number;
  testId?: string;
  onClosed?: () => void;
  closeLabel?: number;
  stepLabel?: (step: number) => string;
  cell?: (row: string) => Child;
  renderRow?: (row: string) => Child;
  children?: Child | ((row: string) => Child);
  initialDetent?: number;
  initialFocus?: string;
  onChoose?: (value: string) => void;
  onUpdateAttrs?: () => void;
  onLinkClick?: (href: string, blockId: string) => void;
  onSelect?: (value: string, details: { index: number }) => void;
  onRetry?: () => unknown;
  totalItems?: number;
  totalX?: number;
  size?: 'sm' | 'md';
  tone?: 'green' | 'danger';
}
export function Widget({ wrapped = true, loop = false }: WidgetProps): Child { return wrapped && loop ? 'x' : null; }`,
  'src/Other.ts': `export interface OtherProps {
  /** @default true */
  loop?: boolean;
  /** @default false */
  mirrored?: boolean;
  /** Unlike Widget's, unwrapped. @default false */
  wrapped?: boolean;
}
export function Other({ mirrored = true }: OtherProps): string { return String(mirrored); }`,
};

let dir;
let findings;
before(() => {
  dir = mkdtempSync(join(tmpdir(), 'prop-names-'));
  writeFileSync(join(dir, 'package.json'), JSON.stringify({ name: 'fixture', exports: { '.': './src/index.ts', './internal/state': './src/internal/state.ts' } }));
  for (const [name, text] of Object.entries(files)) {
    mkdirSync(dirname(join(dir, name)), { recursive: true });
    writeFileSync(join(dir, name), text);
  }
  const compilerOptions = { strict: true, noEmit: true, target: ts.ScriptTarget.ES2020, module: ts.ModuleKind.ESNext, moduleResolution: ts.ModuleResolutionKind.Bundler, types: [] };
  ({ findings } = checkNames({ dirs: [dir], compilerOptions, base: dir }));
});
after(() => rmSync(dir, { recursive: true, force: true }));

const names = rule => findings.filter(each => each.rule === rule).map(each => each.name).sort();

test('is/should/can booleans, but not facts or never arms', () => {
  assert.deepEqual(names('prefix'), ['isOpen']);
});

test('has<X> outside the reviewed list, and beside its own slot', () => {
  assert.deepEqual(names('hasPart'), ['hasSpellCheck']);
  assert.deepEqual(names('hasSlot'), ['hasTitle']);
});

test('*Content typed other than Child', () => {
  assert.deepEqual(names('content'), ['endContent']);
});

test('British spellings in names and values, not in comments', () => {
  assert.deepEqual(names('british'), ["'centre'", 'colour']);
});

test('is* callback parameters', () => {
  assert.deepEqual(names('param'), ['isOpen']);
});

test('internal leaks both ways', () => {
  assert.deepEqual(names('internalExport'), ['GroupState', 'PartContext', 'PartState']);
  assert.deepEqual(names('unexported'), ['Hidden']);
});

test('rule 2 defaults', () => {
  assert.deepEqual(names('defaultDoc'), ['isOpen', 'muted']);
  assert.deepEqual(names('defaultTrue'), ['hasSpellCheck', 'loop', 'wrapped']);
  assert.deepEqual(names('defaultCode'), ['mirrored']);
  assert.deepEqual(names('defaultSame'), ['loop', 'loop']);
});

test('tense, directions, kebab values, labels and render functions', () => {
  assert.deepEqual(names('tense'), ['onClosed']);
  assert.deepEqual(names('direction'), ["'left'"]);
  assert.deepEqual(names('kebab'), ["'bottomEnd'"]);
  assert.deepEqual(names('label'), ['closeLabel']);
  assert.deepEqual(names('render'), ['cell']);
});

test('never arms, initial*, concepts, abbreviations, events, counts, inline unions and vocabularies', () => {
  assert.deepEqual(names('neverArm'), ['gone']);
  assert.deepEqual(names('initial'), ['initialDetent']);
  assert.deepEqual(names('concept'), ['onChoose']);
  assert.deepEqual(names('abbreviation'), ['onUpdateAttrs']);
  assert.deepEqual(names('eventArgs'), ['onLinkClick']);
  assert.deepEqual(names('eventReturn'), ['onRetry']);
  assert.deepEqual(names('count'), ['totalItems']);
  assert.deepEqual(names('unionName'), ['size', 'tone']);
  assert.deepEqual(names('vocabulary'), ["'green'"]);
});

test('the CLI exits 1 and prints JSON', () => {
  let result;
  try {
    execFileSync(process.execPath, [script, '--json', dir], { encoding: 'utf8' });
  } catch (error) {
    result = error;
  }
  assert.equal(result?.status, 1);
  const { findings: printed } = JSON.parse(result.stdout);
  assert.ok(printed.some(each => each.rule === 'prefix' && each.name === 'isOpen'));
});

test('durations end in Ms, limits are min/max prefixes, and the test id is data-testid', () => {
  assert.deepEqual(names('ms'), ['openDelay']);
  assert.deepEqual(names('bounds'), ['valueMin']);
  assert.deepEqual(names('testId'), ['testId']);
});
