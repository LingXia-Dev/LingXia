// A prop written on a component that takes no such prop fails the build, where TypeScript says nothing.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, mkdir, readFile, realpath, rm, symlink, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build, buildChunked } from './support/build.mjs';
import { acceptsProp, audit } from '../compiler/index.mjs';
import { componentPropProblems } from '../compiler/component-props.mjs';
import { moduleChecker, parseSource } from '../compiler/source.mjs';

const view = fileURLToPath(new URL('..', import.meta.url));

// An installed kit that publishes a catalogue, as Liuli does: it filters what it is given itself.
const kit = {
  'node_modules/kit/package.json': JSON.stringify({
    name: 'kit', type: 'module', exports: { '.': './src/index.ts' }, peerDependencies: { '@lingxia/view': '*' }, lingxia: { catalog: './catalog.json' },
  }),
  'node_modules/kit/src/index.ts': "export { Button } from './Button';\n",
  'node_modules/kit/src/press.ts': `
    export type Press<Actions> = (Actions & { to?: never }) | ({ to: { page: string } } & { [K in keyof Actions]?: never });`,
  'node_modules/kit/src/Button.tsx': `
    import type { Press } from './press';
    export interface ButtonOwnProps { label: string; variant?: 'primary' | 'secondary'; disabled?: boolean; 'data-testid'?: string }
    export type ButtonProps = ButtonOwnProps & Press<{ onClick?: () => void }>;
    const dataOf = (props: object): Record<string, unknown> => Object.fromEntries(Object.entries(props).filter(([key]) => key.startsWith('data-')));
    export function Button({ label, variant, disabled, onClick, to, ...rest }: ButtonProps) {
      return <button aria-label={label} disabled={disabled} onClick={onClick ?? (() => {})} {...dataOf(rest)}><text>{label}</text></button>;
    }
    export function Loud(props: ButtonProps) { return <Button {...props} {...{ loud: true }} />; }`,
};

async function project(files, run) {
  const base = await realpath(await mkdtemp(join(tmpdir(), 'lingxia-view-props-')));
  try {
    for (const [name, contents] of Object.entries({ ...kit, ...files })) {
      await mkdir(dirname(join(base, name)), { recursive: true });
      await writeFile(join(base, name), contents);
    }
    await mkdir(join(base, 'node_modules/@lingxia'), { recursive: true });
    await symlink(view, join(base, 'node_modules/@lingxia/view'), 'junction');
    await run(base);
  } finally { await rm(base, { recursive: true, force: true }); }
}

/** The `VIEW_PROP` lines a page's build reports; none when it builds. */
async function problems(page, files = {}, compile = build) {
  let found = [];
  await project({ 'page.tsx': page, ...files }, async root => {
    try { await compile(root, ['page.tsx'], join(root, 'dist')); } catch (error) {
      found = error.message.split('\n').filter(line => /: [A-Z_]+: /.test(line));
      assert.ok(found.length, error.message);
    }
  });
  return found;
}
const page = (jsx, before = '') => `import { Button } from 'kit';\n${before}export function render() { return <page>${jsx}</page>; }\n`;

test('a prop an installed component does not declare is refused, with its place and the nearest one it takes', async () => {
  for (const compile of [build, buildChunked]) {
    assert.deepEqual(await problems(page('<Button label="Save" aria-label="Save the draft" />'), {}, compile),
      ['page.tsx:2:62: VIEW_PROP: aria-label is not a property of <Button>; did you mean label?']);
  }
  // The compiler reads the source, so a silenced type error is still one here.
  assert.deepEqual(await problems(page('\n{/* @ts-ignore */}\n<Button label="Save" varient="primary" />')),
    ['page.tsx:4:22: VIEW_PROP: varient is not a property of <Button>; did you mean variant?']);
  assert.deepEqual(await problems(page('<Button label="Save" zzz-zzz="1" />')),
    ['page.tsx:2:62: VIEW_PROP: zzz-zzz is not a property of <Button>']);
});

test('what a component declares, by any path of its type, builds, and so do data attributes, key and translate', async () => {
  assert.deepEqual(await problems(page(`
    <Button key="a" translate="no" label="Save" variant="primary" disabled data-testid="save" data-state="on" onClick={() => {}} />
    <Button label="Open" to={{ page: 'x' }} />`)), []);
});

test('an object literal in a spread is read, through a const and through both sides of a condition', async () => {
  const wrong = /VIEW_PROP: varient is not a property of <Button> \(spread\); did you mean variant\?/;
  for (const spread of ["{ varient: 'primary' }", 'shared', "open && { varient: 'primary' }", "open ? { variant: 'primary' } : { varient: 'primary' }", "{ ...(open && shared) }"]) {
    const found = await problems(page(`<Button label="Save" {...${spread}} />`, "const shared = { varient: 'primary' };\nconst open = Date.now() > 0;\n"));
    assert.equal(found.length, 1, spread);
    assert.match(found[0], wrong, spread);
  }
  assert.deepEqual(audit('const a = <text {...(on && { onLayuot: f })}>A</text>;', 'page.tsx'),
    ['page.tsx:1:17: VIEW_PROP: onLayuot is not a property of <text> (spread); did you mean onLayout?'], 'an element, the same');
});

test('an object that something else reads as well may hold more than the component takes', async () => {
  const quiet = async (jsx, before, files) => assert.deepEqual(await problems(page(jsx, `${before}\n`), files), [], before + jsx);
  const save = "const save = { label: 'Save', hint: 'Keeps the draft' };";
  await quiet('<Button {...save} /><text>{save.hint}</text>', save);
  await quiet('<Button {...save} /><Hint {...save} />', `${save}\nfunction Hint({ hint }: { label: string; hint: string }) { return <text>{hint}</text>; }`);
  await quiet('<Button {...save} />', `export ${save}`);
  await quiet('<Button {...save} />', "import { save } from './words';", { 'words.ts': `export ${save}\n` });
  await quiet('<Button {...kit} /><kit.Tag />', "const kit = { label: 'Save', Tag: () => <text>New</text> };");
  // An attribute of the same name reads nothing.
  assert.match((await problems(page('<Button {...id} /><text id="a">A</text>', "const id = { label: 'Save', hint: 'B' };\n"))).join(), /hint is not a property of <Button> \(spread\)/);
  // A value of a wider type, and the literal that stands in for it.
  const person = 'interface Person { label: string; hint: string }\ndeclare const person: Person | undefined;';
  await quiet('<Button {...person!} />', person);
  await quiet("<Button {...(person ?? { label: 'Nobody', hint: 'Signed out' })} />", person);
  await quiet("<Button {...(person || { label: 'Nobody', hint: 'Signed out' })} />", person);
  await quiet("<Button {...(person ? person : { label: 'Nobody', hint: 'Signed out' })} />", person);
  await quiet('<Button {...nobody} />', `${person}\nconst nobody: Person = { label: 'Nobody', hint: 'Signed out' };`);
  await quiet('<Button {...nobody} />', `${person}\nconst nobody = { label: 'Nobody', hint: 'Signed out' } satisfies Person;`);
  await quiet('<Button {...nobody} />', `${person}\nconst nobody = { label: 'Nobody', hint: 'Signed out' } as Person;`);
});

test("a component of the app's own: what it hands on decides about a name it does not declare", async () => {
  const own = (component, jsx) => problems(page(jsx, `${component}\n`));
  // Drops it.
  assert.deepEqual(await own('function Card({ title }: { title: string }) { return <text>{title}</text>; }', '<Card title="A" aria-label="B" data-testid="card" />'), [
    "page.tsx:3:57: VIEW_PROP: aria-label is not a property of <Card>, which would drop it: declare it in Card's props and hand it to an element, or remove it",
    "page.tsx:3:72: VIEW_PROP: data-testid is not a property of <Card>, which would drop it: declare it in Card's props and hand it to an element, or remove it",
  ]);
  // Spreads it on an element, or on a component, that takes the one and not the other.
  for (const component of [
    'function Card({ title, ...rest }: { title: string }) { return <view {...rest}><text>{title}</text></view>; }',
    'function Card(props: { title: string }) { const { title, ...rest } = props; return <view {...rest}><text>{title}</text></view>; }',
    'function Box(props: { children?: any }) { return <view {...props} />; }\nconst Card = ({ title, ...rest }: { title: string }) => <Box {...rest}><text>{title}</text></Box>;',
  ]) {
    const found = await own(component, '<Card title="A" aria-label="B" aria-labl="C" />');
    assert.equal(found.length, 1, component);
    assert.match(found[0], /VIEW_PROP: aria-labl is not a property of <Card>/);
  }
  // Goes where the build cannot follow it.
  for (const component of [
    'const pick = (props: object) => props;\nfunction Card({ title, ...rest }: { title: string }) { return <view {...pick(rest)}><text>{title}</text></view>; }',
    'function Card(props: any) { return <text>{props.title}</text>; }',
    'function Card<P extends { title: string }>(props: P) { return <text>{props.title}</text>; }',
    'function Card(props: { [name: string]: string }) { return <text>{props.title}</text>; }',
    'type Loose<T> = T extends string ? { title: T } : never;\nfunction Card(props: Loose<string>) { return <text>{props.title}</text>; }',
    'const table = { Card: (props: { title: string }) => <text>{props.title}</text> };\nconst { Card } = table;',
    // Says it takes more than its first line does.
    'const Base = ({ title }: { title: string }) => <text>{title}</text>;\nconst Card = Base as unknown as Component<{ title: string; "aria-label"?: string }>;',
    'const Base = ({ title }: { title: string }) => <text>{title}</text>;\nconst Card = Base as (props: { title: string; "aria-label"?: string }) => JSX.Element;',
    'function Card(props: { title: string }) { const { title, "aria-label": label } = props as { title: string; "aria-label"?: string }; return <text aria-label={label}>{title}</text>; }',
    'type Spoken = { spoken?: string };\nfunction Card(props: { title: string }) { return <text>{(props as Spoken).spoken ?? props.title}</text>; }',
  ]) assert.deepEqual(await own(`import type { Component } from '@lingxia/view';\n${component}`, component.includes('Spoken') ? '<Card title="A" {...{ spoken: "B" }} />' : '<Card title="A" aria-label="B" />'), [], component);
  assert.match((await own('const Base = ({ title }: { title: string }) => <text>{title}</text>;\nconst Card = Base as any;', '<Card title="A" aria-label="B" />'))[0], /aria-label is not a property of <Card>/, 'any says nothing');
  const cast = (base, jsx) => own(`import type { Component } from '@lingxia/view';\n${base}\nconst Card = Base as Component<{ title: string }>;`, jsx);
  assert.match((await cast('const Base = ({ title }: { title: string }) => <text>{title}</text>;', '<Card title="A" aria-label="B" />'))[0], /aria-label is not a property of <Card>/, 'nor does its code take it');
  for (const base of [
    'const Base = ({ title, ...rest }: { title: string }) => <text {...rest}>{title}</text>;',
    'const Base = ({ title, "aria-label": label }: { title: string; "aria-label"?: string }) => <text aria-label={label}>{title}</text>;',
    'declare const Base: any;',
  ]) assert.deepEqual(await cast(base, '<Card title="A" aria-label="B" />'), [], base);
});

test('a prop that another file adds to the type is taken when the component takes it out', async () => {
  assert.deepEqual(await problems(`import { Card } from './card';
    declare module './card' { interface CardProps { 'aria-label'?: string } }
    export function render() { return <page><Card title="A" aria-label="B" /></page>; }`, {
    'card.tsx': "export interface CardProps { title: string }\nexport function Card({ title, 'aria-label': label }: CardProps) { return <text aria-label={label}>{title}</text>; }\n",
  }), []);
});

test('a component that is a file\'s default export is read, with or without a name', async () => {
  for (const card of ['export default ({ title }: Props) => <text>{title}</text>;', 'export default function ({ title }: Props) { return <text>{title}</text>; }', 'export default function Card({ title }: Props) { return <text>{title}</text>; }']) {
    const found = await problems("import Card from './Card';\nexport function render() { return <page><Card title=\"A\" /><Card title=\"A\" aria-title=\"B\" /></page>; }\n", { 'Card.tsx': `interface Props { title: string }\n${card}\n` });
    assert.deepEqual(found, ['page.tsx:2:75: VIEW_PROP: aria-title is not a property of <Card>; did you mean title?'], card);
  }
});

test('a type a function declares is not the module\'s type of the same name', async () => {
  const jsx = '<Card title="A" aria-label="B" />';
  assert.deepEqual(await problems(`
    type Props = { title: string };
    const seen = (props: Props) => props.title;
    export function render() {
      type Props = { title: string; 'aria-label'?: string };
      const Card = ({ title, 'aria-label': label }: Props) => <text aria-label={label}>{title}</text>;
      return <page>${jsx}<text>{seen({ title: 'A' })}</text></page>;
    }`), []);
  assert.deepEqual(await problems(`
    type Props = { title: string };
    const seen = (props: Props) => props.title;
    function Cards<Props extends { title: string }>({ rows }: { rows: Props[] }) {
      const Card = (props: Props) => <text>{props.title}</text>;
      return <view>{rows.map(row => <Card key={row.title} {...row} {...{ label: 'B' }} />)}</view>;
    }
    export function render() { return <page><Cards rows={[{ title: seen({ title: 'A' }) }]} /></page>; }`), []);
});

test('declared props are followed through the forms a props type is written in', async () => {
  const files = {
    'types.ts': `
      export interface Base { title: string }
      export interface More extends Omit<Base, 'title'> { heading: string }
      export type Sized<T extends string = 'sm'> = { size?: T } & Readonly<More>;
      export type Loose = Base & (string extends string ? { note: string } : never);
      export type Rest = Omit<{ title: string; note: string; 'aria-title'?: string }, keyof Loose>;
      export type Kept = Omit<{ title: string; 'aria-title'?: string }, Drop>;
      type Drop = 'heading' | keyof Base;
      export type Either = { on: boolean; off?: never } | { off: boolean; on?: never };`,
  };
  const before = `
    import type { Component, ComponentProps } from '@lingxia/view';
    import type { Either, Kept, Rest, Sized } from './types';
    const Panel: Component<Sized & Partial<Either>> = ({ heading }) => <text>{heading}</text>;
    function Primary({ label }: Pick<ComponentProps<typeof Button>, 'label' | 'variant'>) { return <text>{label}</text>; }
    function Twice(props: { one: string }): JSX.Element;
    function Twice(props: { two: string }): JSX.Element;
    function Twice(props: any) { return <text>{props.one}</text>; }
    Panel.Head = Primary;
    function Partly(props: Rest) { return <text>{Object.keys(props).length}</text>; }
    function Wholly({ 'aria-title': title }: Kept) { return <text aria-label={title}>A</text>; }\n`;
  const lines = async jsx => (await problems(page(jsx, before), files)).map(line => line.replace(/^.*?VIEW_PROP: /, ''));
  assert.deepEqual(await lines('<Panel heading="A" size="sm" on /><Primary label="A" variant="primary" /><Panel.Head label="A" /><Twice one="A" /><Twice two="A" />'), []);
  assert.deepEqual(await lines('<Panel heading="A" aria-title="B" /><Primary label="A" aria-disabled /><Panel.Head aria-label="A" label="B" />'), [
    "aria-title is not a property of <Panel>, which would drop it: declare it in Panel's props and hand it to an element, or remove it",
    "aria-disabled is not a property of <Primary>, which would drop it: declare it in Primary's props and hand it to an element, or remove it",
    'aria-label is not a property of <Panel.Head>; did you mean label?',
  ]);
  // `keyof` counts when every name in it is known.
  assert.deepEqual(await lines('<Wholly aria-title="A" /><Partly aria-title="A" aria-note="B" />'), []);
  assert.deepEqual(await lines('<Wholly aria-title="A" aria-note="B" />'), ["aria-note is not a property of <Wholly>, which would drop it: declare it in Wholly's props and hand it to an element, or remove it"]);
});

test('the default of a type parameter may name the parameter before it', async () => {
  const before = `
    type Base = { title: string };
    type Noted<Base, All = Base> = All & { note?: string };
    const seen = (base: Base) => base.title;
    function Card({ title }: Noted<{ title: string; 'aria-label'?: string }>) { return <text>{title}{seen({ title })}</text>; }\n`;
  assert.deepEqual(await problems(page('<Card title="A" note="B" aria-label="C" />', before)), []);
  assert.match((await problems(page('<Card title="A" aria-labl="C" />', before)))[0], /aria-labl is not a property of <Card>; did you mean aria-label\?/);
});

test('a list written for one prop holds only what its entries declare', async () => {
  const menu = `
      interface Base { value: string; label: string; 'data-testid'?: string }
      type Entry = (Base & { disabled?: boolean }) | { type: 'divider' };
      interface MenuProps { items: readonly Entry[]; more?: Array<Base> | null; onPick?: (value: string) => void }
      export function Menu({ items }: MenuProps) { return <text>{items.length}</text>; }
      export function Rows<Row>({ rows, label }: { rows: readonly Row[]; label: (row: Row) => string }) { return <text>{rows.map(label).join()}</text>; }`;
  const lines = (before, jsx, from = 'kit') => problems(`import { Menu, Rows } from '${from}';\n${before}\nexport function render() { return <page>${jsx}</page>; }\n`,
    from === 'kit' ? { 'node_modules/kit/src/index.ts': "export { Menu, Rows } from './Menu';\n", 'node_modules/kit/src/Menu.tsx': menu } : { 'menu.tsx': menu });
  assert.deepEqual(await lines("const ITEMS = [{ value: 'a', label: 'A' }, { type: 'divider' as const },\n  { value: 'b', label: 'B', disabld: true }] as const;", '<Menu items={ITEMS} />'), [
    'page.tsx:3:29: VIEW_PROP: disabld is not a property of an entry of items on <Menu>; did you mean disabled?',
  ]);
  assert.deepEqual(await lines("const MORE = [{ value: 'a', label: 'A', hint: 1 }];", '<Menu items={[]} more={MORE} />'), [
    'page.tsx:2:41: VIEW_PROP: hint is not a property of an entry of more on <Menu>',
  ]);

  // Another reader of the list may be the one a key is for: the page, a second component, another file.
  const extra = "const ITEMS = [{ value: 'a', label: 'A', hint: 'first' }];";
  assert.deepEqual(await lines(extra, '<Menu items={ITEMS} /><text>{ITEMS[0].hint}</text>'), []);
  assert.deepEqual(await lines(extra, '<Menu items={ITEMS} /><Rows rows={ITEMS} label={row => row.hint} />'), []);
  assert.deepEqual(await lines(`export ${extra}`, '<Menu items={ITEMS} />'), []);
  assert.deepEqual(await lines(`${extra}\nexport { ITEMS };`, '<Menu items={ITEMS} />'), []);
  // The app's own component may hand on what an entry holds beyond its type.
  assert.deepEqual(await lines(extra, '<Menu items={ITEMS} />', './menu'), []);
  // A row is the app's own.
  assert.deepEqual(await lines(extra, '<Rows rows={ITEMS} label={row => row.hint} />'), []);
  assert.deepEqual(await lines("const ITEMS = [{ value: 'a', label: 'A', 'data-testid': 'a' }];", '<Menu items={ITEMS} />'), []);
});

test("a package's own files are its own to check", async () => {
  await project({ 'page.tsx': page('<Button label="Save" />') }, async root => {
    await writeFile(join(root, 'node_modules/kit/src/index.ts'), "export { Loud as Button } from './Button';\n");
    await build(root, ['page.tsx'], join(root, 'dist'));
  });
});

test('a prop taken out of a file that holds only types is noticed by the next build', async () => {
  await project({
    'types.ts': 'export interface CardProps { title: string; "aria-label"?: string }\n',
    'page.tsx': "import type { CardProps } from './types';\nfunction Card({ title }: CardProps) { return <text>{title}</text>; }\nexport function render() { return <page><Card title=\"A\" aria-label=\"B\" /></page>; }\n",
  }, async root => {
    const out = join(root, 'dist');
    await build(root, ['page.tsx'], out, {}, { dev: true });
    const record = JSON.parse(await readFile(join(root, '.lingxia/gpu-inputs.json'), 'utf8'));
    assert.ok(JSON.stringify(record).includes('types.ts'), 'a session rebuilds the page when the file changes');
    await build(root, ['page.tsx'], out);
    await writeFile(join(root, 'types.ts'), 'export interface CardProps { title: string }\n');
    await assert.rejects(build(root, ['page.tsx'], out), /page\.tsx:3:57: VIEW_PROP: aria-label is not a property of <Card>/);
  });
});

test('a very long file is checked in passing', async () => {
  const rows = Array.from({ length: 2000 }, (_, i) => i);
  const text = `import { Button } from 'kit';
    ${rows.map(i => `const label${i} = load(${i}), more${i} = { disabled: true };\ninterface Props${i} { title: string }\nfunction Card${i}({ title }: Props${i}) { return <text>{title}</text>; }`).join('\n')}
    export const page = <view>${rows.map(i => `<Button label={label${i}} {...more${i}} /><Card${i} title="A" />`).join('\n')}<Button labl="A" /></view>;`;
  await project({}, async root => {
    const file = parseSource(join(root, 'long.tsx'), text), checker = moduleChecker([file]);
    const started = performance.now();
    assert.equal(componentPropProblems([file], checker, acceptsProp).problems.length, 1);
    // Tens of milliseconds; a walk of the file for each of its props takes longer than ten seconds.
    assert.ok(performance.now() - started < 3000);
  });
});
