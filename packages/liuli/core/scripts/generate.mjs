// Writes everything derived from the doc files: the reference pages (docs/<Name>.md), catalog.json
// for agents, and the gallery's component content and pages. `--check` writes nothing and fails on drift.
// A package folder as the argument generates that Liuli package instead; only core's run writes
// the gallery's index (catalog module, category pages, manifest), with the packages gallery/packages.json lists.
import { existsSync, readFileSync, readdirSync, statSync, writeFileSync, mkdirSync } from 'node:fs';
import { basename, dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { transform } from 'esbuild';
import ts from 'typescript';
import { appearances, format, needed, palette, ratio } from './contrast.mjs';
import { galleryPackages } from './gallery-packages.mjs';
import { changeBinding, choiceLine, choicesOf } from './choices.mjs';

const packageArg = process.argv.slice(2).find(arg => !arg.startsWith('--'));
const core = resolve(packageArg ?? resolve(dirname(fileURLToPath(import.meta.url)), '..'));
const folder = basename(core);
const packageName = JSON.parse(readFileSync(join(core, 'package.json'), 'utf8')).name;
const isCore = folder === 'core';
const src = join(core, 'src');
const gallery = resolve(core, '../gallery');
const check = process.argv.includes('--check');
const generated = 'Generated from the doc file by scripts/generate.mjs; do not edit.';

const names = readdirSync(src).filter(name => /^[A-Z]/.test(name) && statSync(join(src, name)).isDirectory()).sort();
const problems = [];
const theme = await palette();

async function loadDoc(name) {
  const file = join(src, name, `${name}.doc.ts`);
  const { code } = await transform(readFileSync(file, 'utf8'), { loader: 'ts', format: 'esm' });
  return (await import(`data:text/javascript;base64,${Buffer.from(code).toString('base64')}`)).doc;
}

// One program over the package, for props and example sources.
const config = ts.parseJsonConfigFileContent(JSON.parse(readFileSync(join(core, 'tsconfig.json'), 'utf8')), ts.sys, core);
const program = ts.createProgram(config.fileNames, config.options);
const checker = program.getTypeChecker();

// A prop's values when its type is a set of string literals, however the type is named; the
// playground offers them as a choice.
const choiceValues = new Map();
const sizeOrder = ['xs', 'sm', 'md', 'lg', 'xl'];
function literalChoices(type) {
  // An icon prop also takes a definition, an object; its names are still the choices.
  const members = (type.isUnion() ? type.types : [type]).filter(member => !(member.flags & ts.TypeFlags.Undefined) && !(member.flags & ts.TypeFlags.Object));
  if (members.length < 2 || !members.every(member => member.isStringLiteral())) return null;
  const values = members.map(member => member.value).sort();
  // Sizes in their order, any other value (an icon's `inline`) after them.
  const rank = value => (sizeOrder.includes(value) ? sizeOrder.indexOf(value) : sizeOrder.length);
  return values.some(value => sizeOrder.includes(value)) ? values.sort((a, b) => rank(a) - rank(b)) : values;
}

/**
 * A prop's allowed values when its type is a union of string or number literals, in the order the
 * type declares them (the alias's declaration, or the prop's own written union); null otherwise.
 */
function declaredValues(type, declaration) {
  const members = (type.isUnion() ? type.types : [type]).filter(member => !(member.flags & ts.TypeFlags.Undefined));
  if (members.length < 2 || !members.every(member => member.isStringLiteral() || member.isNumberLiteral())) return null;
  const written = type.aliasSymbol?.declarations?.find(ts.isTypeAliasDeclaration)?.type ?? declaration?.type;
  const order = written && ts.isUnionTypeNode(written)
    ? written.types.filter(ts.isLiteralTypeNode).map(node => (ts.isStringLiteral(node.literal) ? node.literal.text : Number(node.literal.getText())))
    : [];
  const values = members.map(member => member.value);
  return order.length === values.length && values.every(value => order.includes(value)) ? order : values;
}

/** The exported props type's properties: name, type, required, description, default, and the allowed values of a literal union. */
function props(name, typeName) {
  const component = typeName.replace(/Props$/, '');
  const file = program.getSourceFile(join(src, name, `${name}.tsx`));
  const declaration = file.statements.find(node => (ts.isInterfaceDeclaration(node) || ts.isTypeAliasDeclaration(node)) && node.name.text === typeName);
  if (!declaration) { problems.push(`src/${name}/${name}.doc.ts: propsType ${typeName} is not declared in ${name}.tsx`); return []; }
  const type = checker.getTypeAtLocation(declaration.name);
  const defaults = destructuredDefaults(file, component);
  const binding = changeBinding(ts, checker, type);
  return checker.getPropertiesOfType(type).map(property => {
    const declaration = property.valueDeclaration ?? property.declarations?.[0];
    const propertyType = checker.getTypeOfSymbolAtLocation(property, declaration ?? file);
    const literals = literalChoices(propertyType);
    const values = declaredValues(propertyType, declaration);
    if (literals) choiceValues.set(`${typeName}.${property.name}`, literals);
    const tags = property.getJsDocTags(checker);
    const tagged = tags.find(tag => tag.name === 'default');
    const fallback = tagged ? ts.displayPartsToString(tagged.text).trim() : undefined;
    const written = defaults.get(property.name);
    if (fallback !== undefined && written !== undefined && fallback !== written)
      problems.push(`src/${name}/${name}.tsx: ${property.name}: @default ${fallback} but the code defaults to ${written}`);
    // A word from Liuli's catalogue is named in the description, in English; it reads in the page's language.
    if (fallback === undefined && written !== undefined && !/^!/.test(written) && !written.includes('liuliText('))
      problems.push(`src/${name}/${name}.tsx: ${property.name}: defaults to ${written} without an @default tag`);
    let description = ts.displayPartsToString(property.getDocumentationComment(checker)).replace(/\s+/g, ' ').trim();
    const change = property.name === 'onChange' && binding;
    if (change) {
      const rule = change.requiredWith.length ? 'Required with `value`.' : 'Optional with `value`.';
      description = [description, rule, 'With `bind`, the optional callback runs once after the cell is updated.'].filter(Boolean).join(' ');
    }
    return {
      name: property.name,
      type: typeText(propertyType),
      required: !(property.flags & ts.SymbolFlags.Optional),
      description,
      ...(change ? change : {}),
      ...(values ? { values } : {}),
      ...(fallback !== undefined ? { default: fallback } : {}),
    };
  });
}

/** Props of `typeName` that exclude each other, as groups: `[[['bind'], ['value', 'onChange']]]`. */
function choices(name, typeName) {
  const file = program.getSourceFile(join(src, name, `${name}.tsx`));
  const declaration = file.statements.find(node => (ts.isInterfaceDeclaration(node) || ts.isTypeAliasDeclaration(node)) && node.name.text === typeName);
  return declaration ? choicesOf(ts, checker, checker.getTypeAtLocation(declaration.name)) : [];
}

/**
 * A type as the reference prints it. TypeScript orders a union's members by when it first met
 * each, so an unrelated file can reorder them; a union of string literals is printed sorted.
 */
function typeText(type) {
  // The bound and controlled alternatives can declare the same callback independently.
  if (type.isUnion() && !type.aliasSymbol) {
    const members = type.types.filter(member => !(member.flags & ts.TypeFlags.Undefined));
    if (members.length > 1 && members.every(member => member.getCallSignatures().length)) {
      const signatures = members.map(member => `(${typeText(member)})`);
      return [...new Set(signatures)].join(' | ');
    }
  }
  // `NoInfer<V>` steers inference only; a reader sees `V`.
  const text = checker.typeToString(type, undefined, ts.TypeFormatFlags.NoTruncation | ts.TypeFormatFlags.UseAliasDefinedOutsideCurrentScope)
    .replace(/ \| undefined$/, '').replace(/NoInfer<(\w+)>/g, '$1')
    // The value projection infers the string union before checking the writable cell.
    .replace(/\((Local<V(?: \| null)?>) & \{ readonly value: V \| null; \}\)/g, '$1');
  return /^"[^"|]*"( \| "[^"|]*")+$/.test(text) ? text.split(' | ').sort().join(' | ') : text;
}

/** Defaults written in the component's destructuring: `{ size = 'md' }`. */
function destructuredDefaults(file, name) {
  const found = new Map();
  const component = file.statements.find(node => ts.isFunctionDeclaration(node) && node.name?.text === name);
  if (!component) return found;
  const visit = node => {
    if (ts.isBindingElement(node) && node.initializer && ts.isObjectBindingPattern(node.parent)) {
      const key = (node.propertyName ?? node.name).getText(file).replace(/^['"]|['"]$/g, '');
      found.set(key, node.initializer.getText(file));
    }
    ts.forEachChild(node, visit);
  };
  visit(component);
  return found;
}

/** Each example's source, with relative imports turned into the package's own paths. */
function exampleSources(name) {
  const path = join(src, name, `${name}.examples.tsx`);
  const file = program.getSourceFile(path);
  const text = file.text;
  const imports = file.statements.filter(ts.isImportDeclaration).map(node => node.getText(file)
    .replace(/from '\.\/(\w+)'/, (_, module) => `from '${packageName}/${module}'`)
    .replace(/from '\.\.\/(\w+)\/\w+'/, (_, module) => `from '${packageName}/${module}'`)
    .replace(/from '\.\.\/(density|hue|reorder|gestures)'/, (_, module) => `from '${packageName}/${module}'`));
  const sources = new Map();
  const shared = file.statements.filter(node => ts.isVariableStatement(node) || ts.isTypeAliasDeclaration(node)).map(node => node.getText(file));
  for (const statement of file.statements) {
    if (!ts.isFunctionDeclaration(statement) || !statement.name) continue;
    const body = text.slice(statement.getFullStart(), statement.end).trim();
    const used = shared.filter(declaration => {
      const id = /^(?:const|type)\s+(\w+)/.exec(declaration)?.[1];
      return id && new RegExp(`\\b${id}\\b`).test(body);
    });
    const needed = imports.map(line => {
      const specifiers = /\{([^}]*)\}/.exec(line)?.[1].split(',').map(each => each.trim()).filter(Boolean) ?? [];
      const kept = specifiers.filter(each => new RegExp(`\\b${each.replace(/^type\s+/, '').split(/\s+as\s+/).pop()}\\b`).test([body, ...used].join('\n')));
      return kept.length ? line.replace(/\{[^}]*\}/, `{ ${kept.join(', ')} }`) : null;
    }).filter(Boolean);
    sources.set(statement.name.text, [...needed, '', ...used, ...(used.length ? [''] : []), body].join('\n').replace(/\r\n/g, '\n'));
  }
  return sources;
}

// What an app can change about a component without forking it, read from the recipe so it cannot drift: a
// token's utility, or the token itself inside an arbitrary value (`rounded-[calc(var(--radius-checkbox)*0.8)]`).
const scaleTokens = [...readFileSync(resolve(dirname(fileURLToPath(import.meta.url)), '..', 'tokens.css'), 'utf8').matchAll(/^\s*--(spacing|text|shadow|radius|animate)-([a-z0-9-]+):/gm)]
  .filter(([, , name]) => !name.includes('--'))
  .map(([, kind, name]) => ({ token: `--${kind}-${name}`, pattern: new RegExp(`(?:^|[\\s:])${{ spacing: '(?:min-h|h|w|size|min-w)', text: 'text', shadow: 'shadow', radius: 'rounded(?:-[a-z]{1,2})?', animate: 'animate' }[kind]}-${name}(?![a-z0-9-])|var\\(--${kind}-${name}\\)`) }));
const roleNames = Object.keys((await palette()).roles.light).sort((a, b) => b.length - a.length);
const rolePattern = new RegExp(`(?:bg|text|border(?:-[a-z])?|ring|inset-ring|divide|decoration|fill|stroke)-(${roleNames.map(name => name.replace(/-/g, '\\-')).join('|')})(?![a-z-])`, 'g');

const textRolePattern = new RegExp(`(?:^|[\\s:])text-(${roleNames.filter(name => name.startsWith('text-')).map(name => name.slice(5)).join('|')})(?![a-z-])`, 'g');

// The gallery's playground: each component that opts in, its starting props, and a control for
// every prop that is a plain value. A doc names its component by its props type: Code's is CodeBlock.
const propsTypes = new Map();
const folders = new Map();
const componentOf = entry => propsTypes.get(entry.name).replace(/Props$/, '');
// A state prop the playground keeps for the component, through the handler that reports it.
const bindings = [['value', 'onChange'], ['open', 'onOpenChange']];
/** The keys of what `playground()` in a component's examples file returns: the props that are not plain values. */
function fixtureKeys(name) {
  const file = program.getSourceFile(join(src, name, `${name}.examples.tsx`));
  const fixture = file?.statements.find(node => ts.isFunctionDeclaration(node) && node.name?.text === 'playground' && node.modifiers?.some(m => m.kind === ts.SyntaxKind.ExportKeyword));
  if (!fixture) return null;
  const [signature] = checker.getSignaturesOfType(checker.getTypeAtLocation(fixture.name), ts.SignatureKind.Call);
  return checker.getPropertiesOfType(signature.getReturnType()).map(property => property.name);
}
function playgroundControl(entry, prop) {
  // What a menu offers goes with the handler of its command, and the playground has none.
  if (/^can[A-Z]/.test(prop.name)) return null;
  if (/^(className|data-testid|glassId)$|ClassName$|^aria-/.test(prop.name)) return null;
  const base = { name: prop.name, required: prop.required };
  if (prop.type === 'boolean') return { ...base, kind: 'boolean' };
  if (prop.type === 'string') return { ...base, kind: 'text' };
  // A node-or-string prop the doc starts from a string is played as text.
  if (prop.type === 'Child' && typeof entry.playground?.props[prop.name] === 'string') return { ...base, kind: 'text' };
  if (prop.type === 'number') return { ...base, kind: 'number' };
  const options = choiceValues.get(`${propsTypes.get(entry.name)}.${prop.name}`);
  return options ? { ...base, kind: 'choice', options } : null;
}

function playgroundModule(entries) {
  const playable = entries.filter(entry => entry.playground);
  const data = playable.map(entry => {
    const doc = `src/${folders.get(entry.name)}/${folders.get(entry.name)}.doc.ts`;
    const fixed = entry.playground.fixture ? fixtureKeys(folders.get(entry.name)) : [];
    if (fixed === null) problems.push(`${doc}: playground: fixture is set, but ${folders.get(entry.name)}.examples.tsx exports no \`playground()\``);
    const has = name => entry.props.some(prop => prop.name === name);
    const binds = Object.fromEntries(bindings.filter(([state, handler]) => has(state) && has(handler)));
    const covered = new Set([...(fixed ?? []), ...Object.keys(binds), ...Object.values(binds)]);
    for (const prop of entry.props)
      if (prop.required && !covered.has(prop.name) && !playgroundControl(entry, prop)) problems.push(`${doc}: playground: ${prop.name} is required and not a plain value; return it from the examples file's \`playground()\``);
    // A bound `value` is edited on the component itself; `open` keeps its switch, which opens an overlay.
    const controls = entry.props.filter(prop => !(fixed ?? []).includes(prop.name) && !(prop.name === 'value' && binds.value)).map(prop => playgroundControl(entry, prop)).filter(Boolean);
    for (const [name, value] of Object.entries(entry.playground.props)) {
      const control = controls.find(each => each.name === name);
      const fits = control && (control.kind === 'choice' ? control.options.includes(value) : typeof value === { boolean: 'boolean', text: 'string', number: 'number' }[control.kind]);
      if (!fits && !(name in binds)) problems.push(`${doc}: playground: ${name} is not a plain-value prop of ${entry.name}, or ${JSON.stringify(value)} is not one of its values`);
    }
    for (const control of controls)
      if (control.required && !(control.name in entry.playground.props) && !(control.name in binds)) problems.push(`${doc}: playground: ${control.name} is required and has no starting value`);
    // A kept state starts from a value: the component would otherwise show one it was never given.
    for (const state of Object.keys(binds)) {
      const prop = entry.props.find(each => each.name === state);
      if (prop && !(state in entry.playground.props) && !(fixed ?? []).includes(state)) problems.push(`${doc}: playground: ${state} is kept through ${binds[state]} and needs a starting value`);
    }
    const { opener } = entry.playground;
    if (opener !== undefined && binds.open === undefined) problems.push(`${doc}: playground: opener is set, but ${entry.name} keeps no open through onOpenChange`);
    return { name: entry.name, component: componentOf(entry), defaults: entry.playground.props, controls, fixed: fixed ?? [], binds, ...(opener === undefined ? {} : { opener }) };
  });
  return [
    `// ${generated}`,
    ...playable.map(entry => `import { ${componentOf(entry)} } from '${entry.import}';`),
    ...playable.filter(entry => entry.playground.fixture).map(entry => `import { playground as ${entry.name}Fixture } from '../../core/src/${folders.get(entry.name)}/${folders.get(entry.name)}.examples';`),
    '',
    "export interface PlaygroundControl { name: string; required: boolean; kind: 'boolean' | 'text' | 'number' | 'choice'; options?: string[] }",
    '/** A prop the playground holds: a plain value, or the data a component reports through its handler (a date, a list). */',
    'type Leaf = string | number | boolean | null;',
    'type Flat = Leaf | readonly Leaf[] | { readonly [key: string]: Leaf };',
    'export type PlaygroundValue = Flat | readonly Flat[] | { readonly [key: string]: Flat };',
    'export type PlaygroundProps = Record<string, PlaygroundValue>;',
    '/** `fixed`: props the examples file gives, not plain values. `binds`: a state prop and the handler the playground keeps it through. `opener`: the label of the stage\'s button that opens it. */',
    'export interface PlaygroundEntry { name: string; component: string; defaults: PlaygroundProps; controls: PlaygroundControl[]; fixed: string[]; binds: Record<string, string>; opener?: string }',
    '',
    `export const playgroundEntries: PlaygroundEntry[] = ${JSON.stringify(data, null, 2)};`,
    '',
    '/** The chosen component, drawn from the props in hand; `set` keeps a state prop it reports. */',
    'export function PlaygroundSubject({ name, props, set }: { name: string; props: PlaygroundProps; set: (prop: string, value: PlaygroundValue) => void }) {',
    ...playable.map(entry => {
      const binds = data.find(each => each.name === entry.name).binds;
      const handlers = Object.entries(binds).map(([state, handler]) => ` ${handler}={(next: unknown) => set(${JSON.stringify(state)}, next as PlaygroundValue)}`).join('');
      return `  if (name === ${JSON.stringify(entry.name)}) return <${componentOf(entry)}${entry.playground.fixture ? ` {...(${entry.name}Fixture() as any)}` : ''} {...(props as any)}${handlers} />;`;
    }),
    '  return null;',
    '}',
    '',
  ].join('\n');
}

function classesOf(value) {
  return typeof value === 'string' ? [value] : value && typeof value === 'object' ? Object.values(value).flatMap(classesOf) : [];
}

function theming(recipeMap, entry) {
  const classes = classesOf(recipeMap).join(' ');
  const classProps = [...entry.props.map(prop => ({ ...prop, on: '' })), ...Object.entries(entry.otherProps).flatMap(([component, rows]) => rows.map(prop => ({ ...prop, on: component })))]
    .filter(prop => /^class(Name)?$|ClassName$/.test(prop.name))
    .map(prop => ({ name: prop.name, on: prop.on, description: prop.description }));
  return {
    classProps,
    tokens: scaleTokens.filter(each => each.pattern.test(classes)).map(each => each.token),
    // `text-muted` is the role `text-muted` as a text color, not the role `muted`.
    roles: [...new Set([...[...classes.matchAll(rolePattern)].map(match => match[1]), ...[...classes.matchAll(textRolePattern)].map(match => `text-${match[1]}`)])].sort(),
  };
}

const kebab = name => name.replace(/([a-z])([A-Z])/g, '$1-$2').toLowerCase();
const cell = text => String(text).replace(/\|/g, '\\|').replace(/\n/g, ' ');

function reference(doc, entry) {
  const a = doc.accessibility;
  const lines = [
    `<!-- ${generated} -->`, '', `# ${doc.name}`, '', `${doc.summary}. Status: ${doc.status}.`, '',
    '```ts', `import { ${entry.exports.join(', ')} } from '${entry.import}';`, '```', '', doc.description, '',
    '## Examples', '',
  ];
  for (const example of entry.examples) {
    lines.push(`### ${example.title}`, '');
    if (example.description) lines.push(example.description, '');
    lines.push('```tsx', example.source, '```', '');
  }
  const table = (heading, rows) => {
    lines.push(heading, '', '| Prop | Type | Default | Description |', '| --- | --- | --- | --- |');
    for (const prop of rows)
      lines.push(`| \`${prop.name}\`${prop.required ? ' (required)' : ''} | \`${cell(prop.type)}\` | ${prop.default ? `\`${cell(prop.default)}\`` : ''} | ${cell(prop.description)} |`);
  };
  table('## Props', entry.props);
  if (entry.choices.length) lines.push('', ...entry.choices.map(choice => `- ${choiceLine(choice)}.`));
  for (const [component, rows] of Object.entries(entry.otherProps)) {
    lines.push('');
    table(`## ${component} props`, rows);
  }
  lines.push('', '## Anatomy', '', '| Part | Element | Required | Description |', '| --- | --- | --- | --- |');
  for (const part of doc.anatomy) lines.push(`| ${part.part} | \`<${entry.parts[part.part] ?? '?'}>\` | ${part.required ? 'yes' : 'no'} | ${cell(part.description)} |`);
  const t = entry.theming;
  lines.push('', '## What an app may override', '');
  if (t.classProps.length) for (const prop of t.classProps) lines.push(`- \`${prop.name}\`${prop.on ? ` on ${prop.on}` : ''}: ${prop.description || 'classes merged after the component\'s own, so they win.'}`);
  else lines.push('- No class props: it takes its look from its props, the tokens and the roles below.');
  lines.push(t.tokens.length ? `- Scale tokens it reads, set in the app's stylesheet under \`@theme\`: ${t.tokens.map(token => `\`${token}\``).join(', ')}.` : '- It reads no Liuli scale token.');
  lines.push(t.roles.length ? `- Color roles it paints with, set by the theme: ${t.roles.map(role => `\`${role}\``).join(', ')}.` : '- It paints with no color role of its own.');
  lines.push('', '## Accessibility', '');
  lines.push(`- Pattern: ${a.pattern ?? 'none'}.`, `- Name: ${a.name ?? 'none; its content is read'}.`);
  lines.push(`- Description: ${a.description.length ? a.description.join(', then ') : 'none'}.`);
  if (a.states.length) lines.push(`- States: ${a.states.map(state => `${state.state} (from ${state.from})`).join('; ')}.`);
  for (const key of a.keyboard) lines.push(`- ${key.keys[0].toUpperCase()}${key.keys.slice(1)}: ${key.effect}.`);
  if (a.target) lines.push(`- Press target: ${Object.entries(a.target).map(([size, px]) => `${size} ${px} px`).join(', ')}.`);
  for (const note of a.notes ?? []) lines.push(`- ${note}`);
  lines.push('', '| Contrast | Pair | Minimum | Light | Dark |', '| --- | --- | --- | --- | --- |');
  for (const pair of a.contrast) {
    const cells = appearances.map(appearance => {
      const result = ratio(theme.roles[appearance], pair);
      if (result.missing) return 'needs the resolved palette';
      return result.value >= needed(pair) ? format(result.value) : `${format(result.value)}, below`;
    });
    const roles = `\`${pair.pair[0]}\` on \`${pair.pair[1]}\`${pair.over ? ` over \`${pair.over}\`` : ''}`;
    lines.push(`| ${pair.what} | ${roles} | ${pair.minimum} | ${cells.join(' | ')} |`);
  }
  lines.push('', `Ratios are computed from ${theme.source} and rounded down.`);
  lines.push('', '## Guidance', '', ...doc.guidance.do.map(item => `- Do: ${item}`), ...doc.guidance.dont.map(item => `- Don't: ${item}`));
  if (doc.gaps.length) {
    lines.push('', '## Not yet', '', '| Missing | Needs | Meanwhile |', '| --- | --- | --- |');
    for (const gap of doc.gaps) lines.push(`| ${cell(gap.missing)} | ${cell(gap.needs)} | ${cell(gap.today)} |`);
  }
  if (doc.limits?.length) lines.push('', '## Limits', '', ...doc.limits.map(limit => `- ${limit}`));
  if (doc.related?.length) lines.push('', `Related: ${doc.related.join(', ')}.`);
  return `${lines.join('\n')}\n`;
}

const jsx = text => `{${JSON.stringify(text)}}`;
// A gallery string a translation can replace: `doc` shows the translation while its source hash
// still matches this English.
const docJsx = (key, text) => `{doc(${JSON.stringify(key)}, ${JSON.stringify(text)})}`;
/** FNV-1a of the English, as `components/docText.ts` computes it: a translation names the text it translated. */
const sourceHash = text => {
  let hash = 0x811c9dc5;
  for (let i = 0; i < text.length; i++) hash = Math.imul(hash ^ text.charCodeAt(i), 0x01000193) >>> 0;
  return hash.toString(16).padStart(8, '0');
};
/** The gallery strings of one component, by key: its lead, tagline and each shown example's title. */
function galleryStrings(doc) {
  const page = doc.gallery.page;
  const strings = [[`${doc.name}.tagline`, doc.gallery.tagline]];
  if (!page) return [...strings, ...doc.examples.map(example => [`${doc.name}.examples.${example.name}`, example.title])];
  strings.push([`${doc.name}.lead`, page.lead]);
  if (page.parts) strings.push([`${doc.name}.examples.${page.parts.name}`, page.parts.title]);
  for (const key of ['variants', 'sizes', 'states', 'inContext']) for (const ref of page[key] ?? []) strings.push([`${doc.name}.examples.${ref.name}`, ref.title]);
  return strings;
}

/** The names a component's gallery shows, in page order, each once. */
function galleryNames(doc) {
  const page = doc.gallery.page;
  if (!page) return doc.examples.map(example => example.name);
  return [...new Set([page.hero, ...(page.parts ? [page.parts.name] : []), ...['variants', 'sizes', 'states', 'inContext'].flatMap(key => (page[key] ?? []).map(ref => ref.name))])];
}

/** A component's gallery content: its examples in page order, without the page around them. */
function galleryContent(doc) {
  const page = doc.gallery.page;
  const lines = [
    `// ${generated}`,
    `import { ${galleryNames(doc).join(', ')} } from '../../${folder}/src/${doc.name}/${doc.name}.examples';`,
    ...(page ? ["import { t } from '@lingxia/view';"] : []),
    `import { ${page ? 'Lead, ' : ''}PageSection, Stage${page?.states ? ', StageGrid' : ''} } from '../components/Layout';`,
    "import { doc } from '../components/docText';",
    '',
    'export function Content() {',
    '  return (',
    '    <>',
  ];
  const bare = page?.stage === 'bare' ? ' bare' : '';
  const caption = ref => docJsx(`${doc.name}.examples.${ref.name}`, ref.title);
  const stage = (ref, indent) => [`${indent}<Stage caption=${caption(ref)}${bare}>`, `${indent}  <${ref.name} />`, `${indent}</Stage>`];
  // A state is always framed and named as one, so a loading or empty specimen never reads as the page failing.
  const state = (ref, indent) => [`${indent}<Stage caption={t('section.stateCaption', { title: doc(${JSON.stringify(`${doc.name}.examples.${ref.name}`)}, ${JSON.stringify(ref.title)}) })}>`, `${indent}  <${ref.name} />`, `${indent}</Stage>`];
  if (!page) {
    for (const example of doc.examples)
      lines.push(`      <PageSection title=${docJsx(`${doc.name}.examples.${example.name}`, example.title)}>`, '        <Stage>', `          <${example.name} />`, '        </Stage>', '      </PageSection>');
  } else {
    lines.push(`      <Lead text=${docJsx(`${doc.name}.lead`, page.lead)}${bare}>`, `        <${page.hero} />`, '      </Lead>');
    if (page.parts)
      lines.push("      <PageSection title={t('section.parts')}>", `        <Stage caption=${caption(page.parts)} bare>`, `          <${page.parts.name} />`, '        </Stage>', '      </PageSection>');
    for (const key of ['variants', 'sizes', 'states', 'inContext']) {
      const refs = page[key];
      if (!refs?.length) continue;
      // A staged state can pass for a fault, so its section says first that it is staged.
      const own = key === 'states' && page.statesTitle ? `section.${camel(kebab(doc.name))}` : 'section';
      const title = key === 'states' && page.statesTitle ? `${own}.states` : `section.${key}`;
      const note = key === 'states' ? ` note={t('${own}.statesNote')}` : '';
      lines.push(`      <PageSection title={t('${title}')}${note}>`);
      if (key === 'states') lines.push(page.statesLayout === 'stack' ? '        <StageGrid stack>' : '        <StageGrid>', ...refs.flatMap(ref => state(ref, '          ')), '        </StageGrid>');
      else lines.push(...refs.flatMap(ref => stage(ref, '        ')));
      lines.push('      </PageSection>');
    }
  }
  lines.push('    </>', '  );', '}', '');
  return lines.join('\n');
}

/**
 * A phone page: its content in the gallery's scrolling page. The desktop workspace shows the same
 * content beside the sidebar, so a page's body lives in content/, never here.
 */
/** A pushed page's Logic: the gallery's shared page Logic, named so it can hand off to the workspace. */
const pageLogic = page => [
  `// ${generated}`,
  "import { definePage } from '@lingxia/logic';",
  "import { audioNext, audioPause, audioPlay, audioPrevious, audioRate, audioRepeat, audioSeek, audioSkipTo, player } from '../../logic/audio';",
  "import { publish, returnToWorkspaceWhenWide, signIn } from '../../logic/pages';",
  '',
  'export default definePage({',
  '  follow: { audio: player.state },',
  '  setup(thisPage) {',
  '    let unwatch: (() => void) | undefined;',
  '    let covered = false;',
  '    return {',
  '      onLoad() {',
  `        unwatch = returnToWorkspaceWhenWide(${JSON.stringify(page)}, thisPage.env, () => covered);`,
  '      },',
  '      onShow() {',
  '        covered = false;',
  '      },',
  '      onHide() {',
  '        covered = true;',
  '      },',
  '      onUnload() {',
  '        unwatch?.();',
  '      },',
  '      actions: {',
  '        publish,',
  '        signIn,',
  '        audioPlay, audioPause, audioSeek, audioNext, audioPrevious, audioSkipTo, audioRate, audioRepeat,',
  '      },',
  '    };',
  '  },',
  '});',
  '',
].join('\n');

// `title` is the page's literal title or catalogue key, written as its `config` literal.
function pageWrapper(page, title, { isFilled = false } = {}) {
  const shown = typeof title === 'string' ? `'${title}'` : `{ message: '${title.message}' }`;
  return [
    `// ${generated}`,
    `import { Content } from '../../content/${page}';`,
    "import { GalleryPage } from '../../components/Layout';",
    "import type { PageConfig } from '@lingxia/view';",
    '',
    `export const config = { title: ${shown} } satisfies PageConfig;`,
    '',
    'export function render() {',
    '  return (',
    isFilled ? '    <GalleryPage isFilled>' : '    <GalleryPage>',
    '      <Content />',
    '    </GalleryPage>',
    '  );',
    '}',
    '',
  ].join('\n');
}

// The package's own status, shown once on the home page.
const packageStatus = 'preview';
// A tagline fits one line of a half-width home tile on a 360 pt screen at footnote size, in the
// widest system face (HarmonyOS Sans).
const taglineLimit = 19;

// The gallery's categories, in home order: Foundations and Patterns hold the guide pages, the rest
// hold components by their doc's `category`.
const categoriesPath = join(gallery, 'categories.json');
const categories = existsSync(categoriesPath) ? JSON.parse(readFileSync(categoriesPath, 'utf8')) : [];
// The names a category's icon may take: Liuli's own set.
const iconNames = new Set(Object.keys(JSON.parse(readFileSync(resolve(dirname(fileURLToPath(import.meta.url)), '../icons/icons.json'), 'utf8')).icons));
const guideCategories = new Set(['foundations', 'patterns']);
const categoryTitles = Object.fromEntries(categories.filter(category => !guideCategories.has(category.id)).map(category => [category.id, category.title]));
const categoryPage = id => `category-${id}`;

// Foundations and Patterns are hand-written gallery pages listed in gallery/guides.json; each has a
// tile specimen in gallery/components/Specimens.tsx named after its page.
const inCategory = (entries, category) => entries.filter(entry => entry.category === category).sort((a, b) => a.gallery.order - b.gallery.order);
const pascal = page => page.replace(/(^|-)([a-z])/g, (_, __, letter) => letter.toUpperCase());
// A message key's segment is camelCase.
const camel = page => page.replace(/-([a-z])/g, (_, letter) => letter.toUpperCase());
const guideSpecimen = guide => `${pascal(guide.page)}Specimen`;

/** A tile per member: its specimen, name and line, opening its page. */
function tileLines({ name, tagline, isWide, page, specimen }) {
  return [
    '        <Tile',
    `          name=${name}`,
    `          tagline=${tagline}`,
    ...(isWide ? ['          isWide'] : []),
    `          page=${jsx(page)}`,
    '          onSelect={onSelect}',
    `          testId=${jsx(`open-${page}`)}`,
    '        >',
    `          <${specimen} />`,
    '        </Tile>',
  ];
}

/** One category's content: its line, then a tile per member. */
function categoryContent(category, tiles, imports) {
  return [
    `// ${generated}`,
    ...imports,
    "import { t } from '@lingxia/view';",
    "import { Category, Tile } from '../components/Layout';",
    "import { doc } from '../components/docText';",
    '',
    'export function Content({ onSelect }: { onSelect?: (page: string) => void }) {',
    '  return (',
    '    <>',
    `      <text className="text-body text-muted">{t(${JSON.stringify(`category.${category.id}.lead`)})}</text>`,
    `      <Category title={t(${JSON.stringify(`count.${category.id === 'foundations' ? 'guides' : category.id === 'patterns' ? 'patterns' : 'components'}`)}, { count: ${tiles.length} })}>`,
    ...tiles.flatMap((tile, index) => tileLines({ ...tile, isWide: tiles.length % 2 === 1 && index === tiles.length - 1 })),
    '      </Category>',
    '    </>',
    '  );',
    '}',
    '',
  ].join('\n');
}

/** What the home page and its search read: generated, so a new component needs no home edit. */
function indexModule(entries, guides) {
  const component = entry => ({ name: entry.name, page: kebab(entry.name), category: entry.category, summary: entry.summary, keywords: entry.keywords ?? [] });
  const guide = (list, category) => list.map(each => ({ name: each.title, page: each.page, category, summary: each.summary ?? each.tagline, keywords: [] }));
  const all = [...guide(guides.foundations, 'foundations'), ...Object.keys(categoryTitles).flatMap(category => inCategory(entries, category).map(component)), ...guide(guides.patterns, 'patterns')];
  const counted = categories.map(({ lead, ...category }) => ({ ...category, page: categoryPage(category.id), count: all.filter(entry => entry.category === category.id).length })).filter(category => category.count > 0);
  return [
    `// ${generated}`,
    '',
    "import type { ConfiguredPageName } from '@lingxia/logic';",
    "import type { IconName } from '@liulidesign/core/Icon';",
    '',
    'export interface GalleryEntry { name: string; page: ConfiguredPageName; category: string; summary: string; keywords: string[] }',
    'export interface GalleryCategory { id: string; title: string; icon: IconName; description: string; page: ConfiguredPageName; count: number }',
    '',
    `export const entries: GalleryEntry[] = ${JSON.stringify(all, null, 2)};`,
    '',
    `export const galleryCategories: GalleryCategory[] = ${JSON.stringify(counted, null, 2)};`,
    '',
    `export const version = ${JSON.stringify(JSON.parse(readFileSync(join(core, 'package.json'), 'utf8')).version)};`,
    `export const packageStatus: 'preview' | 'stable' = ${JSON.stringify(packageStatus)};`,
    '',
  ].join('\n');
}

/**
 * Every page's content by page name, for the desktop workspace, which shows them in one page. It
 * imports every example, so only the workspace page imports it.
 */
function contentsModule(entries, guides) {
  const pages = [
    ...categories.filter(category => (guideCategories.has(category.id) ? guides[category.id] : inCategory(entries, category.id)).length).map(category => categoryPage(category.id)),
    ...guides.foundations.map(guide => guide.page),
    ...Object.keys(categoryTitles).flatMap(category => inCategory(entries, category).map(entry => kebab(entry.name))),
    ...guides.patterns.map(guide => guide.page),
  ];
  return [
    `// ${generated}`,
    "import type { Component } from '@lingxia/view';",
    ...pages.map(page => `import { Content as ${pascal(page)} } from '../content/${page}';`),
    '',
    '/** In the workspace, a category\'s tiles show a page through `onSelect`; the other contents ignore it. */',
    'export type GalleryContent = Component<{ onSelect?: (page: string) => void }>;',
    '',
    `export const filledPages = new Set<string>(${JSON.stringify([...guides.foundations, ...guides.patterns].filter(guide => guide.layout === 'fill').map(guide => guide.page))});`,
    '',
    'export const contents: Record<string, GalleryContent> = {',
    ...pages.map(page => `  ${JSON.stringify(page)}: ${pascal(page)},`),
    '};',
    '',
  ].join('\n');
}

const outputs = new Map();
const catalog = [];
// Where each `Component:name` export comes from, so the root entry only merges one value re-exported twice.
const exportOrigins = new Map();
for (const name of names) {
  const doc = await loadDoc(name);
  propsTypes.set(doc.name, doc.propsType);
  folders.set(doc.name, name);
  // The doc files are loaded as plain modules here, so their shape is checked here as well as by tsc.
  const docPath = `src/${name}/${name}.doc.ts`;
  for (const state of doc.accessibility.states)
    if (typeof state !== 'object' || !state.state || !state.from) problems.push(`${docPath}: each state names the state and the prop it comes from`);
  for (const gap of doc.gaps)
    if (typeof gap !== 'object' || !gap.missing || !gap.needs || !gap.today) problems.push(`${docPath}: a gap says what is missing, what it needs and what ships today; a plain limitation goes in limits`);
  for (const limit of doc.limits ?? [])
    if (typeof limit !== 'string' || !limit.trim()) problems.push(`${docPath}: a limit is one sentence`);
  const recipe = await import(`data:text/javascript;base64,${Buffer.from((await transform(readFileSync(join(src, name, `${name}.recipe.ts`), 'utf8'), { loader: 'ts', format: 'esm' })).code).toString('base64')}`);
  const parts = recipe[doc.recipe.parts] ?? {};
  const component = program.getSourceFile(join(src, name, `${name}.tsx`));
  // The module's exported functions and the values it re-exports (`export { useJinshuNav } from …`).
  const exports = component.statements.flatMap(node => {
    if (ts.isFunctionDeclaration(node) && node.name && node.modifiers?.some(m => m.kind === ts.SyntaxKind.ExportKeyword)) {
      exportOrigins.set(`${name}:${node.name.text}`, `src/${name}/${name}.tsx`);
      return [node.name.text];
    }
    if (ts.isExportDeclaration(node) && !node.isTypeOnly && node.exportClause && ts.isNamedExports(node.exportClause)) {
      const from = node.moduleSpecifier && ts.isStringLiteral(node.moduleSpecifier) ? join('src', name, node.moduleSpecifier.text) : `src/${name}/${name}.tsx`;
      return node.exportClause.elements.filter(element => !element.isTypeOnly).map(element => {
        exportOrigins.set(`${name}:${element.name.text}`, `${from}#${(element.propertyName ?? element.name).text}`);
        return element.name.text;
      });
    }
    return [];
  });
  const sources = exampleSources(name);
  const entry = {
    name: doc.name,
    import: `${packageName}/${name}`,
    exports,
    category: doc.category,
    status: doc.status,
    since: doc.since,
    summary: doc.summary,
    description: doc.description,
    keywords: doc.keywords,
    props: props(name, doc.propsType),
    otherProps: Object.fromEntries((doc.otherPropsTypes ?? []).map(type => [type.replace(/Props$/, ''), props(name, type)])),
    choices: choices(name, doc.propsType),
    parts,
    accessibility: doc.accessibility,
    examples: doc.examples.map(example => ({ ...example, source: sources.get(example.name) ?? '' })),
    gaps: doc.gaps,
    limits: doc.limits,
    playground: doc.playground,
    theming: undefined,
    related: doc.related ?? [],
    gallery: doc.gallery,
  };
  if (!(doc.category in categoryTitles)) problems.push(`src/${name}/${name}.doc.ts: category ${doc.category} is not in gallery/categories.json`);
  const named = doc.accessibility.name;
  if (named !== null && ![entry.props, ...Object.values(entry.otherProps)].flat().some(prop => prop.name === named)) problems.push(`${docPath}: accessibility.name is ${JSON.stringify(named)}, which is not a prop of ${doc.propsType} or of the components beside it`);
  if (!/^\d{4}-\d{2}-\d{2}$/.test(doc.since ?? '')) problems.push(`src/${name}/${name}.doc.ts: since must be YYYY-MM-DD`);
  const tagline = doc.gallery.tagline ?? '';
  if (!tagline || tagline.length > taglineLimit || tagline.endsWith('.')) problems.push(`src/${name}/${name}.doc.ts: gallery.tagline must be 1 to ${taglineLimit} characters without a trailing period`);
  if (!Number.isInteger(doc.gallery.order) || doc.gallery.order < 1) problems.push(`src/${name}/${name}.doc.ts: gallery.order must be a whole number from 1`);
  for (const shown of [doc.gallery.specimen, ...galleryNames(doc)])
    if (!sources.has(shown)) problems.push(`src/${name}/${name}.doc.ts: gallery shows ${shown}, which ${name}.examples.tsx does not export`);
  for (const example of entry.examples) if (!example.source) problems.push(`src/${name}/${name}.doc.ts: example ${example.name} has no source`);
  entry.theming = theming(recipe[doc.recipe.map] ?? {}, entry);
  catalog.push(entry);
  outputs.set(join(core, 'docs', `${name}.md`), reference(doc, entry));
  const page = join(gallery, 'pages', kebab(name));
  outputs.set(join(gallery, 'content', `${kebab(name)}.tsx`), galleryContent(doc));
  outputs.set(join(page, 'index.tsx'), pageWrapper(kebab(name), name));
  outputs.set(join(page, 'index.ts'), pageLogic(kebab(name)));
}
outputs.set(join(core, 'catalog.json'), `${JSON.stringify({ generated, components: catalog }, null, 2)}\n`);
// The package's root entry: each component module's exported functions and its types, so
// `@liulidesign/core` gives what each subpath documents; consts shared between modules stay behind.
{
  // A value two modules both re-export (a shared provider) is given once; two different values under one name fail.
  const given = new Map();
  const modules = [...catalog].sort((x, y) => x.name.localeCompare(y.name)).flatMap(entry => {
    const own = entry.exports.filter(name => {
      const origin = exportOrigins.get(`${entry.name}:${name}`);
      if (!given.has(name)) return given.set(name, { origin, by: entry.name }), true;
      const first = given.get(name);
      if (first.origin !== origin) problems.push(`src/index.ts: ${entry.name} and ${first.by} both export ${name}, from different modules; rename one`);
      return false;
    });
    return [`export { ${own.join(', ')} } from './${entry.name}/${entry.name}';`, `export type * from './${entry.name}/${entry.name}';`];
  });
  const shared = isCore ? ['density', 'hue', 'reorder', 'gestures/index'].map(module => `export * from './${module}';`) : [];
  outputs.set(join(core, 'src', 'index.ts'), `// Generated by scripts/generate.mjs from the catalog; do not edit.\n${[...modules, ...shared].join('\n')}\n`);
}

// The README's component list: how many there are and what each import gives, between two markers.
const readmePath = join(core, 'README.md');
if (existsSync(readmePath)) {
  const readme = readFileSync(readmePath, 'utf8').replace(/\r\n/g, '\n');
  const [start, end] = ['<!-- components:start -->', '<!-- components:end -->'];
  const [from, to] = [readme.indexOf(start), readme.indexOf(end)];
  if (from < 0 || to < from) problems.push('README.md: the component list needs its <!-- components:start --> and <!-- components:end --> markers');
  else {
    const inOrder = Object.keys(categoryTitles).flatMap(category => inCategory(catalog, category));
    const listed = [...inOrder, ...catalog.filter(entry => !inOrder.includes(entry))];
    const rows = listed.map(entry => `| \`${entry.import}\` | ${entry.exports.join(', ')} | ${cell(entry.summary)} |`);
    const list = [
      start,
      isCore
        ? `${catalog.length} components. Import any of them from \`${packageName}\`, or from its own path; a second component in a row (\`AvatarGroup\`, \`Spinner\`) has a path of its own too:`
        : `${catalog.length} components, each at its own import path, and all of their exports from \`${packageName}\`:`,
      '',
      '| Import | Exports | What it is |',
      '| --- | --- | --- |',
      ...rows,
      '',
    ].join('\n');
    outputs.set(readmePath, `${readme.slice(0, from)}${list}${readme.slice(to)}`);
  }
}
// The gallery's index holds every listed package's components, so core's run reads the others' catalogs.
const folderOf = new Map(catalog.map(entry => [entry, folder]));
const siblings = !isCore ? [] : galleryPackages(resolve(core, '..'), folder)
  .flatMap(({ name, catalog: path }) => JSON.parse(readFileSync(path, 'utf8')).components.map(entry => (folderOf.set(entry, name), entry)));
for (const entry of siblings) if (!(entry.category in categoryTitles)) problems.push(`${folderOf.get(entry)}/catalog.json: ${entry.name}: category ${entry.category} is not in gallery/categories.json`);
const shown = [...catalog, ...siblings];
for (const category of Object.keys(categoryTitles)) {
  const orders = inCategory(shown, category).map(entry => entry.gallery.order);
  if (new Set(orders).size !== orders.length) problems.push(`gallery.order repeats within ${category}: ${orders.join(', ')}`);
}
if (isCore) {
  // A gallery without guide pages has neither file.
  const guidesPath = join(gallery, 'guides.json');
  const guides = existsSync(guidesPath) ? JSON.parse(readFileSync(guidesPath, 'utf8')) : { foundations: [], patterns: [] };
  const specimensPath = join(gallery, 'components', 'Specimens.tsx');
  const specimens = existsSync(specimensPath) ? readFileSync(specimensPath, 'utf8') : '';
  const componentPages = new Set(shown.map(entry => kebab(entry.name)));
  for (const guide of [...guides.foundations, ...guides.patterns]) {
    const where = `gallery/guides.json: ${guide.page}`;
    // A component page would overwrite the guide's hand-written content file.
    if (componentPages.has(guide.page)) problems.push(`${where}: page collides with a component page of the same name`);
    if (!guide.tagline || guide.tagline.length > taglineLimit || guide.tagline.endsWith('.')) problems.push(`${where}: tagline must be 1 to ${taglineLimit} characters without a trailing period`);
    const content = join(gallery, 'content', `${guide.page}.tsx`);
    if (!existsSync(content) || !/export function Content\b/.test(readFileSync(content, 'utf8'))) problems.push(`${where}: content/${guide.page}.tsx does not export Content`);
    const title = { message: `guide.${camel(guide.page)}.title` };
    outputs.set(join(gallery, 'pages', guide.page, 'index.tsx'), pageWrapper(guide.page, title, { isFilled: guide.layout === 'fill' }));
    outputs.set(join(gallery, 'pages', guide.page, 'index.ts'), pageLogic(guide.page));
    if (!new RegExp(`export function ${guideSpecimen(guide)}\\b`).test(specimens)) problems.push(`${where}: components/Specimens.tsx does not export ${guideSpecimen(guide)}`);
  }
  outputs.set(join(gallery, 'components', 'playground.generated.tsx'), playgroundModule(shown));
  outputs.set(join(gallery, 'components', 'catalog.generated.ts'), indexModule(shown, guides));
  outputs.set(join(gallery, 'components', 'contents.generated.ts'), contentsModule(shown, guides));
  for (const category of categories) {
    const isGuide = guideCategories.has(category.id);
    const members = isGuide ? guides[category.id] : inCategory(shown, category.id);
    if (!members.length) continue;
    if (!iconNames.has(category.icon)) problems.push(`gallery/categories.json: ${category.id}: icon ${JSON.stringify(category.icon)} is not in Liuli's icon set`);
    const tiles = isGuide
      ? members.map(guide => ({ name: `{t(${JSON.stringify(`guide.${camel(guide.page)}.title`)})}`, tagline: `{t(${JSON.stringify(`guide.${camel(guide.page)}.tagline`)})}`, page: guide.page, specimen: guideSpecimen(guide) }))
      : members.map(entry => ({ name: jsx(entry.name), tagline: docJsx(`${entry.name}.tagline`, entry.gallery.tagline), page: kebab(entry.name), specimen: `${entry.name}Specimen` }));
    const imports = isGuide
      ? [`import { ${members.map(guideSpecimen).join(', ')} } from '../components/Specimens';`]
      : members.map(entry => `import { ${entry.gallery.specimen} as ${entry.name}Specimen } from '../../${folderOf.get(entry)}/src/${entry.name}/${entry.name}.examples';`);
    const dir = join(gallery, 'pages', categoryPage(category.id));
    outputs.set(join(gallery, 'content', `${categoryPage(category.id)}.tsx`), categoryContent(category, tiles, imports));
    outputs.set(join(dir, 'index.tsx'), pageWrapper(categoryPage(category.id), { message: `category.${category.id}.title` }));
    outputs.set(join(dir, 'index.ts'), pageLogic(categoryPage(category.id)));
  }
  for (const id of Object.keys(categoryTitles)) if (!categories.some(category => category.id === id)) problems.push(`gallery/categories.json lacks ${id}`);
  // The gallery's catalogue: categories.json and guides.json are the source of their English words,
  // so their keys are written here; the rest of the catalogue is the gallery's own, kept as it is.
  const catalogPath = join(gallery, 'i18n', 'en.json');
  if (existsSync(catalogPath)) {
    const own = Object.entries(JSON.parse(readFileSync(catalogPath, 'utf8'))).filter(([key]) => !/^(category|guide|section)\./.test(key));
    const message = (defaultMessage, description) => ({ defaultMessage, description });
    const words = [
      ...categories.flatMap(category => [
        [`category.${category.id}.title`, message(category.title, 'A gallery category: its home row, workspace heading and page title.')],
        [`category.${category.id}.description`, message(category.description, `The line under ${category.title} on the home page; one short line on a phone.`)],
        [`category.${category.id}.lead`, message(category.lead ?? category.description, `The sentence that opens the ${category.title} page.`)],
      ]),
      ...[...guides.foundations, ...guides.patterns].flatMap(guide => [
        [`guide.${camel(guide.page)}.title`, message(guide.title, 'A guide page: its tile, workspace entry and page title.')],
        [`guide.${camel(guide.page)}.tagline`, message(guide.tagline, `The line on the ${guide.title} tile; one line of a half-width phone tile.`)],
        [`guide.${camel(guide.page)}.summary`, message(guide.summary ?? guide.tagline, `What a search result for ${guide.title} says it holds.`)],
      ]),
      ['section.parts', message('Parts', 'A component page heading: the labeled anatomy of the component.')],
      ['section.variants', message('Variants', 'A component page heading: the forms the component takes.')],
      ['section.sizes', message('Sizes', 'A component page heading: the component at each size.')],
      ['section.states', message('States', 'A component page heading: the component in each of its states.')],
      ['section.statesNote', message('Each state is set by its props so you can see it. Nothing here is waiting, missing or broken.', 'The note under States: the specimens are staged, so none reads as the page failing.')],
      ['section.inContext', message('In context', 'A component page heading: the component inside a realistic screen.')],
      ['section.stateCaption', message('State: {title}', 'Over a staged state on a component page. title = what the state is, such as "Disabled".')],
      // A component that names its own states section.
      ...shown.filter(entry => entry.gallery.page?.statesTitle).flatMap(({ name, gallery: { page } }) => [
        [`section.${camel(kebab(name))}.states`, message(page.statesTitle, `The States heading of the ${name} page.`)],
        [`section.${camel(kebab(name))}.statesNote`, message(page.statesNote ?? 'Each state is set by its props so you can see it. Nothing here is waiting, missing or broken.', `The note under the ${name} page's states; they are staged, so none reads as the page failing.`)],
      ]),
    ];
    outputs.set(catalogPath, `${JSON.stringify(Object.fromEntries([...own, ...words]), null, 2)}\n`);
  }
  // Component pages' own words: en.json is the template translators copy, each entry with the hash of
  // its English; a translation keeps that hash, so changed English shows as English until re-translated.
  const docsDir = join(gallery, 'i18n', 'docs');
  const english = Object.fromEntries(shown.flatMap(galleryStrings).sort(([a], [b]) => a.localeCompare(b)).map(([key, text]) => [key, { text, source: sourceHash(text) }]));
  outputs.set(join(docsDir, 'en.json'), `${JSON.stringify(english, null, 2)}\n`);
  const translations = {};
  for (const file of existsSync(docsDir) ? readdirSync(docsDir).filter(name => name.endsWith('.json') && name !== 'en.json').sort() : []) {
    const language = file.replace(/\.json$/, '');
    const entries = Object.entries(JSON.parse(readFileSync(join(docsDir, file), 'utf8')));
    // A key the English no longer has is pruned; a translation's text is never touched.
    const kept = entries.filter(([key]) => key in english);
    if (kept.length !== entries.length) outputs.set(join(docsDir, file), `${JSON.stringify(Object.fromEntries(kept), null, 2)}\n`);
    translations[language] = Object.fromEntries(kept.map(([key, entry]) => [key, [entry.text, entry.source]]));
  }
  outputs.set(join(gallery, 'components', 'docWords.generated.ts'), [
    `// ${generated}`,
    '',
    '/** Translations of component pages\' words by language: key → [text, hash of the English it translates]. */',
    `export const docWords: Readonly<Record<string, Readonly<Record<string, readonly [string, string]>>>> = ${JSON.stringify(translations, null, 2)};`,
    '',
  ].join('\n'));
  // Every directory under pages/ is a page, so one no entry, category or guide owns is a leftover.
  const shownCategories = categories.filter(category => (guideCategories.has(category.id) ? guides[category.id] : inCategory(shown, category.id)).length);
  const owned = new Set(['home', ...shownCategories.map(category => categoryPage(category.id)), ...guides.foundations.map(guide => guide.page), ...Object.keys(categoryTitles).flatMap(category => inCategory(shown, category).map(entry => kebab(entry.name))), ...guides.patterns.map(guide => guide.page)]);
  for (const page of readdirSync(join(gallery, 'pages'))) {
    if (statSync(join(gallery, 'pages', page)).isDirectory() && !owned.has(page)) problems.push(`gallery/pages/${page} is no catalog page; delete it`);
  }
}

if (problems.length) {
  for (const problem of problems) console.log(problem);
  process.exit(1);
}
const stale = [];
for (const [path, contents] of outputs) {
  // A Windows checkout writes CRLF; the line endings are not drift.
  const current = existsSync(path) ? readFileSync(path, 'utf8').replace(/\r\n/g, '\n') : null;
  if (current === contents) continue;
  stale.push(relative(resolve(core, '..'), path));
  if (!check) { mkdirSync(dirname(path), { recursive: true }); writeFileSync(path, contents); }
}
if (check && stale.length) {
  console.log(`out of date; run node scripts/generate.mjs:\n${stale.map(path => `  ${path}`).join('\n')}`);
  process.exit(1);
}
console.log(check ? 'liuli generate: up to date' : stale.length ? `wrote ${stale.length} file${stale.length === 1 ? '' : 's'}` : 'liuli generate: up to date');
