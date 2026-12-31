// Writes docs/schema.md: the functions and types of `/schema` and the board's `nav`, in the words of their doc comments.
// Run in the package: node scripts/schema-doc.mjs [--check]. `--check` writes nothing and fails on drift.
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import ts from 'typescript';
import { packageFolder as root } from './samples.mjs';

const target = join(root, 'docs/schema.md');
const config = ts.parseJsonConfigFileContent(ts.readConfigFile(join(root, 'tsconfig.json'), ts.sys.readFile).config, ts.sys, root);
const program = ts.createProgram(config.fileNames, config.options);
const checker = program.getTypeChecker();
const problems = [];

const exportsOf = path => checker.getExportsOfModule(checker.getSymbolAtLocation(program.getSourceFile(join(root, path)))).map(symbol => [symbol.name, symbol.flags & ts.SymbolFlags.Alias ? checker.getAliasedSymbol(symbol) : symbol]);
const docOf = (name, symbol) => {
  const text = ts.displayPartsToString(symbol.getDocumentationComment(checker)).replace(/\n(?!- )/g, ' ').trim();
  if (!text) problems.push(`${name} has no comment.`);
  const fallback = symbol.getJsDocTags(checker).find(tag => tag.name === 'default');
  return `${text}${/[.!?:]$/.test(text) ? '' : '.'}${fallback ? ` Default: ${ts.displayPartsToString(fallback.text)}.` : ''}`;
};
const written = node => node.getText().replace(/\s+/g, ' ').replace(/\bedit\./g, '');
const signature = (name, node) => `${name}(${node.parameters.map(written).join(', ')})${node.type ? `: ${written(node.type)}` : ''}`;
const formsOf = symbol => symbol.declarations.flatMap(node => {
  const value = ts.isVariableDeclaration(node) ? node.initializer : node;
  return value && (ts.isFunctionDeclaration(value) || ts.isArrowFunction(value)) ? [value] : [];
}).filter((node, _, all) => all.length === 1 || !node.body);
const block = text => `\`\`\`ts\n${text}\n\`\`\``;
const cell = text => text.replace(/\n+/g, ' ').replace(/\|/g, '\\|');

const all = exportsOf('src/schema/index.ts');
const functions = all.filter(([, symbol]) => formsOf(symbol).length);
const isType = symbol => symbol.declarations.some(node => ts.isInterfaceDeclaration(node) || ts.isTypeAliasDeclaration(node));
const constants = all.filter(([, symbol]) => symbol.flags & ts.SymbolFlags.BlockScopedVariable && !formsOf(symbol).length);
const constant = ([name, symbol]) => {
  const fields = checker.getPropertiesOfType(checker.getTypeOfSymbol(symbol)).map(field => {
    const value = checker.getTypeOfSymbol(field);
    if (!value.isLiteral()) problems.push(`${name}.${field.name} needs a literal value.`);
    return `${field.name}: ${checker.typeToString(value)}`;
  });
  return `### ${name}\n\n${docOf(name, symbol)}\n\n${block(`const ${name} = { ${fields.join(', ')} } as const;`)}`;
};
const describe = list => list.map(([name, symbol]) => `### ${name}\n\n${block(formsOf(symbol).map(node => signature(name, node)).join('\n'))}\n\n${docOf(name, symbol)}`).join('\n\n');

const classes = all.filter(([, symbol]) => symbol.flags & ts.SymbolFlags.Class);
const describeClass = ([name, symbol]) => {
  const node = symbol.declarations.find(ts.isClassDeclaration);
  const members = node.members.map(member => ts.isConstructorDeclaration(member) ? `${signature('constructor', member)};` : written(member));
  const base = node.heritageClauses?.map(written).join(' ') ?? '';
  return `### ${name}\n\n${docOf(name, symbol)}\n\n${block(`class ${name} ${base} {\n  ${members.join('\n  ')}\n}`)}`;
};

const nav = new Map(exportsOf('src/HuapingEditor/HuapingEditor.tsx'));
const members = name => checker.getPropertiesOfType(checker.getDeclaredTypeOfSymbol(nav.get(name)));
const rows = (name, onto) => members(name).map(symbol => {
  const [node] = symbol.declarations;
  const text = ts.isMethodSignature(node) ? signature(`${onto}.${symbol.name}`, node) : `${onto}.${symbol.name}: ${written(node.type)}`;
  const doc = ts.displayPartsToString(symbol.getDocumentationComment(checker)) ? docOf(`${name}.${symbol.name}`, symbol) : '';
  return `| \`${cell(text)}\` | ${cell(doc)} |`;
}).join('\n');

const types = all.filter(([, symbol]) => isType(symbol)).map(([name, symbol]) => [name, symbol.declarations.find(node => ts.isInterfaceDeclaration(node) || ts.isTypeAliasDeclaration(node))]).sort(([a], [b]) => (a < b ? -1 : 1));

function typeSection([name, node]) {
  let body;
  if (name === 'SketchOptions') {
    body = '`SketchOptions<Kind>` combines [`SketchExtras`](#sketchextras) with the [options for that kind](sketch.md#options). Each field is optional.';
  } else if (name === 'ElementPatch') {
    const kept = new Map(exportsOf('src/schema/fields.ts')).get('KeptField');
    const names = checker.getDeclaredTypeOfSymbol(kept).types.map(type => `\`${type.value}\``);
    body = `A patch takes the fields of the [element](#drawingelement) except ${names.join(', ')}. Leave a field out to keep it. Give null to clear an optional field. An \`update\` op also accepts \`type\` for a [plain shape](#plainshape).`;
  } else {
    body = block(node.getSourceFile().text.slice(node.getStart(node.getSourceFile(), true), node.end).replace(/^export /m, ''));
  }
  return `### ${name}\n\n${body}`;
}

function optionTable() {
  const source = program.getSourceFile(join(root, 'src/schema/sketch.ts'));
  const looks = source.statements.filter(ts.isVariableStatement).flatMap(statement => statement.declarationList.declarations).find(node => node.name.getText() === 'LOOKS');
  const options = new Map();
  for (const kind of checker.getTypeAtLocation(looks.name).getProperties()) {
    for (const field of checker.getTypeArguments(checker.getTypeOfSymbol(kind))) {
      if (!field.isStringLiteral()) throw new Error(`Unknown option on ${kind.name}.`);
      if (!options.has(field.value)) options.set(field.value, []);
      options.get(field.value).push(`\`${kind.name}\``);
    }
  }
  if (!options.size) throw new Error('No sketch options found.');
  return ['| Option | Works on |', '| --- | --- |', ...[...options].map(([key, kinds]) => `| \`${key}\` | ${kinds.join(', ')} |`)].join('\n');
}

const text = `<!-- Generated from the types by scripts/schema-doc.mjs; do not edit. -->

# Drawings and \`nav\`

The functions and types of \`@liulidesign/huaping/schema\`, for Logic and pages, and the handle of \`useHuapingNav()\`.
To write a drawing or change one by names see [sketch](sketch.md). For the source see [its reference](source.md).

- [Edits](#edits) · [Reading and writing](#reading-and-writing) · [Constants](#constants) · [\`nav\`](#nav) · [Types](#types)

## Edits

Use [\`sketch()\`](#sketch) to edit a drawing. The same calls work in \`source.edit\`, \`agent.edit\` and \`nav.edit\`.

\`\`\`ts
// logic/tidy.ts
import type { HuapingSource } from '@liulidesign/huaping/source';

export function tidy(source: HuapingSource, ids: readonly string[]) {
  return source.edit(plan => plan.align(ids, 'left').distribute(ids, 'y'), { by: 'person' });
}
\`\`\`

## Reading and writing

${describe(functions)}

${classes.map(describeClass).join('\n\n')}

## Constants

${constants.map(constant).join('\n\n')}

## nav

${docOf('HuapingNavHandle', nav.get('HuapingNavHandle'))}

| Call | What it does |
| --- | --- |
${rows('HuapingNavHandle', 'nav')}

What \`nav.state\` has:

| Field | What it is |
| --- | --- |
${rows('HuapingNavState', 'nav.state')}

What \`nav.toImage\` takes:

| Option | What it is |
| --- | --- |
${rows('HuapingImageOptions', 'options')}

## Types

${types.map(typeSection).join('\n\n')}
`;

const sketch = join(root, 'docs/sketch.md');
const guide = readFileSync(sketch, 'utf8');
const markers = /<!-- options:start -->[\s\S]*?<!-- options:end -->/;
if (!markers.test(guide)) problems.push('docs/sketch.md needs markers for the options table.');
const updated = guide.replace(markers, `<!-- options:start -->\n${optionTable()}\n<!-- options:end -->`);
const headings = new Set([...text.matchAll(/^### (.+)$/gm)].map(([, name]) => name));
for (const [name] of all) if (!headings.has(name)) problems.push(`${name} has no section in docs/schema.md.`);
if (problems.length) {
  for (const problem of problems) console.error(problem);
  process.exit(1);
}
if (!process.argv.includes('--check')) {
  writeFileSync(target, text);
  if (guide !== updated) writeFileSync(sketch, updated);
} else if (guide !== updated) {
  console.error('docs/sketch.md is out of date: run `npm run generate`.');
  process.exit(1);
} else if (!existsSync(target) || readFileSync(target, 'utf8') !== text) {
  console.error('docs/schema.md is out of date: run `npm run generate`.');
  process.exit(1);
}
console.log(`docs/schema.md: ${functions.length} functions, ${types.length} types.`);
