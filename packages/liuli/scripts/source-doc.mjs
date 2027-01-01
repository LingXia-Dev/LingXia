// Writes docs/source.md of a package that keeps its documents in a source, from the types of its src/source/index.ts:
// every option, method, result, reason and thing that waits, in the words of their doc comments.
// Run in the package: node ../scripts/source-doc.mjs [--check]. `--check` writes nothing and fails on drift.
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import ts from 'typescript';

const args = process.argv.slice(2);
const root = resolve(args.find(arg => !arg.startsWith('--')) ?? '.');
const target = join(root, 'docs/source.md');
const { name: packageName } = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8'));
const config = ts.parseJsonConfigFileContent(JSON.parse(readFileSync(join(root, 'tsconfig.json'), 'utf8')), ts.sys, root);
const program = ts.createProgram(config.fileNames, config.options);
const checker = program.getTypeChecker();
const index = program.getSourceFile(join(root, 'src/source/index.ts'));
const problems = new Set();

const exported = new Map(checker.getExportsOfModule(checker.getSymbolAtLocation(index)).map(symbol => [symbol.name, symbol.flags & ts.SymbolFlags.Alias ? checker.getAliasedSymbol(symbol) : symbol]));
const declarationOf = symbol => symbol.declarations?.find(node => ts.isInterfaceDeclaration(node) || ts.isTypeAliasDeclaration(node) || ts.isFunctionDeclaration(node) || ts.isVariableDeclaration(node));
const isType = symbol => Boolean(symbol.declarations?.some(node => ts.isInterfaceDeclaration(node) || ts.isTypeAliasDeclaration(node)));
/** `Huaping` of `createHuapingSources`. */
const brand = [...exported.keys()].map(name => /^create(\w+)Sources$/.exec(name)?.[1]).find(Boolean);
if (!brand) throw new Error('src/source/index.ts exports no create…Sources.');

/** What this package calls what it keeps. */
const noun = checker.getDeclaredTypeOfSymbol(exported.get(`${brand}SourceState`)).getProperty('drawing') ? 'drawing' : 'document';
/** Types whose section has another title than their name. */
const TITLES = { [`${brand}SourceOptions`]: 'What the app gives', [`${brand}Sources`]: 'All of them', [`${brand}Source`]: `One ${noun}`, WaitingItem: 'What waits', [`${brand}Agent`]: 'As an agent' };
const anchor = name => (TITLES[name] ?? name).toLowerCase().replace(/[^\w\- ]/g, '').replace(/ /g, '-');
/** The text of a comment: lines of one paragraph are joined, those of a list stay. */
const tidy = text => text.trim().split('\n').reduce((all, line) => {
  const is = line.trim();
  return !all ? is : !is || /^- /.test(is) || all.endsWith('\n') ? `${all}\n${is}` : `${all} ${is}`;
}, '');
const docOf = symbol => tidy(ts.displayPartsToString(symbol.getDocumentationComment(checker)));
const tagOf = (symbol, name) => {
  const tag = symbol.getJsDocTags(checker).find(each => each.name === name);
  return tag && ts.displayPartsToString(tag.text).trim();
};
/** The comment right before a node, also on its own line, where the compiler gives it to nobody; that of a member of a union stands before its `|`. */
function rawCommentOf(node) {
  const { text } = node.getSourceFile();
  const { types } = node.parent;
  const at = types?.indexOf(node) ?? -1;
  const from = at > 0 ? types[at - 1].end : at === 0 ? node.parent.pos : node.pos;
  const isBeside = ({ end }) => !text.slice(end, node.getStart()).includes('\n');
  const [last] = [...(ts.getTrailingCommentRanges(text, from) ?? []).filter(isBeside), ...(ts.getLeadingCommentRanges(text, from) ?? [])].slice(-1);
  return last ? text.slice(last.pos, last.end).replace(/^\/\*\*?|\*\/$/g, '').replace(/^\s*\* ?/gm, '') : '';
}
const commentOf = node => tidy(rawCommentOf(node).replace(/@\w[^]*$/, ''));
/** The type as the source writes it, on one line and without the comments in it and the `readonly` of a field; a list that may not be changed says so. */
const written = node => {
  const { text } = node.getSourceFile();
  const holes = [];
  const visit = each => { for (const range of ts.getLeadingCommentRanges(text, each.pos) ?? []) if (range.pos >= node.getStart()) holes.push(range); ts.forEachChild(each, visit); };
  visit(node);
  let [out, at] = ['', node.getStart()];
  for (const { pos, end } of [...new Map(holes.map(range => [range.pos, range])).values()].sort((a, b) => a.pos - b.pos)) { out += text.slice(at, pos); at = end; }
  return `${out}${text.slice(at, node.end)}`.replace(/\breadonly (?=[\w$]+\??:|\[)/g, '').replace(/\s+/g, ' ').replace(/^\| /, '').trim();
};
const cell = text => text.replace(/\n+/g, ' ').replace(/\|/g, '\\|');
const code = text => `\`${text.replace(/`/g, "'")}\``;
/** A type in a table, and a link to it where this page has it. */
const linked = new Set();
const named = text => {
  const [own] = [...text.matchAll(/\b[A-Z]\w+/g)].map(([name]) => name).filter(name => linked.has(name));
  return own && !text.includes('{') ? `[${code(text)}](#${anchor(own)})` : code(text);
};

/** An interface also has what it extends, after its own; one of its own in place of an inherited one of the same name. */
function membersOf(node) {
  if (ts.isTypeAliasDeclaration(node)) return ts.isTypeLiteralNode(node.type) ? node.type.members : null;
  if (!ts.isInterfaceDeclaration(node)) return null;
  return checker.getPropertiesOfType(checker.getTypeAtLocation(node.name)).flatMap(({ declarations = [] }) => declarations);
}
const unionOf = node => {
  if (!ts.isTypeAliasDeclaration(node)) return null;
  const type = node.type;
  if (ts.isUnionTypeNode(type)) return type.types;
  if (ts.isIntersectionTypeNode(type)) {
    const joined = type.types.find(part => ts.isParenthesizedTypeNode(part) && ts.isUnionTypeNode(part.type));
    if (joined) return joined.type.types;
  }
  return null;
};
const literalOf = node => (ts.isLiteralTypeNode(node) && ts.isStringLiteral(node.literal) ? node.literal.text : null);
/** What a comment's list says of each `value`. */
const listed = doc => new Map([...doc.matchAll(/^- `([\w-]+)`: (.+)$/gm)].map(([, value, text]) => [value, text]));
const symbolOf = member => checker.getSymbolAtLocation(member.name);
const docFor = member => docOf(symbolOf(member)) || commentOf(member);
const defaultOf = member => tagOf(symbolOf(member), 'default') ?? /@default ([^@]+)/.exec(rawCommentOf(member))?.[1].trim();

function table(heads, rows) {
  return [`| ${heads.join(' | ')} |`, `| ${heads.map(() => '---').join(' | ')} |`, ...rows.map(row => `| ${row.join(' | ')} |`)].join('\n');
}
const sentence = text => { const all = text.replace(/(^|[.!?] )([a-z])/g, (_, start, letter) => start + letter.toUpperCase()); return all && !/[.!?:]$/.test(all) ? `${all}.` : all; };

/** Its fields: `isGiven` for what the app hands in, where each that may be left out says what happens then. */
function fields(node, owner, isGiven, other) {
  const variants = other && new Map(membersOf(other).map(member => [member.name.text, member]));
  const members = membersOf(node);
  if (variants) for (const [name, member] of variants) if (!members.some(each => each.name.text === name)) members.push(member);
  const rows = members.filter(member => ts.isPropertySignature(member) || ts.isMethodSignature(member)).map(member => {
    const symbol = symbolOf(member);
    const doc = docFor(member);
    const fallback = defaultOf(member);
    const isOptional = Boolean(member.questionToken);
    if (isGiven && isOptional && fallback === undefined && !/\b(without|left out|otherwise)\b/i.test(doc)) problems.add(`${owner}.${symbol.name} may be left out, and its comment does not say what happens then: write "@default …" or "Without it …".`);
    let type = ts.isMethodSignature(member) ? `(${member.parameters.map(written).join(', ')}) => ${written(member.type)}` : written(member.type);
    const variant = variants?.get(symbol.name);
    let required = isGiven && !isOptional ? ', required' : '';
    if (variant && variant !== member) {
      if (type !== written(variant.type)) type += ` | ${written(variant.type)}`;
      if (isOptional && !variant.questionToken && symbol.name !== 'saveMode') required = ", required with `saveMode: 'auto'`";
    }
    return [`${code(isOptional && !isGiven ? `${symbol.name}?` : symbol.name)}${required}`, cell(named(type)), cell([sentence(doc), fallback && `Default: ${/^['"\d[{]|^(true|false)$/.test(fallback) ? code(fallback) : fallback}.`].filter(Boolean).join(' '))];
  });
  return table([isGiven ? 'Option' : 'Field', 'Type', 'What it is'], rows);
}

/** What an object in a union has: its own fields, and as written what it takes from elsewhere. */
function shapeOf(node) {
  if (ts.isParenthesizedTypeNode(node)) return shapeOf(node.type);
  if (ts.isTypeLiteralNode(node)) return { members: [...node.members], also: [] };
  if (!ts.isIntersectionTypeNode(node)) return null;
  const parts = node.types.map(each => shapeOf(each) ?? { members: [], also: [written(each)] });
  return { members: parts.flatMap(({ members }) => members), also: parts.flatMap(({ also }) => also) };
}
const valuesOf = ({ type }) => { const all = (ts.isUnionTypeNode(type) ? [...type.types] : [type]).map(literalOf); return all.includes(null) ? null : all; };

/** A union by `status` or `kind`, or of plain values: each with what its list, or its own comment, says. */
function cases(node, owner) {
  const doc = docOf(checker.getSymbolAtLocation(node.name));
  const said = listed(doc);
  const intro = doc.replace(/^- .+$/gm, '').trim();
  const common = ts.isIntersectionTypeNode(node.type) ? node.type.types.filter(ts.isTypeLiteralNode).flatMap(part => [...part.members]) : [];
  const members = unionOf(node).flatMap(member => {
    if (!common.length || !ts.isTypeReferenceNode(member)) return [member];
    const base = exported.get(written(member));
    if (!base) return [member];
    for (const [key, text] of listed(docOf(base))) if (!said.has(key)) said.set(key, text);
    return unionOf(declarationOf(base)) ?? [member];
  });
  /** Told by the type's own words where they name it. */
  const isTold = value => intro.includes(`\`${value}\``);
  const rows = [];
  let key = null;
  const others = [];
  for (const member of members) {
    const value = literalOf(member);
    if (value !== null) {
      const text = said.get(value) ?? commentOf(member);
      if (!text && !isTold(value)) problems.add(`${owner}: nothing says what '${value}' means.`);
      rows.push([value, { text, parts: [] }]);
      continue;
    }
    const shape = shapeOf(member);
    const own = shape?.members.find(each => ['status', 'kind', 'outcome'].includes(each.name.text) && valuesOf(each));
    if (!own) { others.push(member); continue; }
    key ??= own.name.text;
    const values = valuesOf(own);
    const parts = partsOf({ ...shape, members: [...common, ...shape.members] }, own);
    // Each has a word of its own.
    if (values.length > 1 && values.every(value => said.has(value))) { for (const value of values) rows.push([value, { text: said.get(value), parts }]); continue; }
    const name = values.join(' or ');
    const text = values.map(value => said.get(value)).filter(Boolean).join(' ') || commentOf(member);
    rows.push([name, { text, parts }]);
  }
  for (const [name] of rows.filter(([name, { text }]) => key && !text && !name.split(' or ').every(isTold) && !rows.some(([other, { text }]) => other === name && text))) problems.add(`${owner}: nothing says when it is '${name}'.`);
  const isPlain = rows.every(([, { parts }]) => !parts.length);
  const isBare = isPlain && rows.every(([, { text }]) => !text);
  const body = isBare ? (rows.length ? `One of: ${rows.map(([value]) => code(value)).join(', ')}.` : '') : table([key ? code(key) : 'Value', ...(isPlain ? [] : ['With']), 'What it says'], rows.map(([value, { text, parts }]) => [value.split(' or ').map(code).join(' or '), ...(isPlain ? [] : [cell(parts.join('<br>'))]), cell(sentence(text))]));
  const also = others.length ? `${rows.length ? 'Also' : 'One of'}: ${others.map(member => named(written(member))).join(', ')}.` : '';
  return [intro, body, also].filter(Boolean).join('\n\n');
}

/** Each method, with all the ways to call it and a link to what it gives. */
function methods(node, onto) {
  const all = new Map();
  for (const member of membersOf(node)) if (ts.isMethodSignature(member) || (ts.isPropertySignature(member) && ts.isFunctionTypeNode(member.type))) all.set(member.name.text, [...(all.get(member.name.text) ?? []), member]);
  return [...all].map(([name, forms]) => {
    const signature = form => {
      const call = ts.isMethodSignature(form) ? form : form.type;
      return `${onto}.${name}${call.typeParameters ? `<${call.typeParameters.map(written).join(', ')}>` : ''}(${call.parameters.map(written).join(', ')}): ${written(call.type)}`;
    };
    const docs = forms.map(form => sentence(tidy(ts.getJSDocCommentsAndTags(form).map(each => ts.getTextOfJSDocComment(each.comment) ?? '').join('\n')) || commentOf(form)));
    // An option written where it is taken says there what it does.
    const options = forms.flatMap(form => (ts.isMethodSignature(form) ? form : form.type).parameters.flatMap(({ type }) => (type && ts.isTypeLiteralNode(type) ? type.members.map(member => `- ${code(member.name.text)}: ${sentence(docFor(member))}${defaultOf(member) ? ` Default: ${code(defaultOf(member))}.` : ''}`) : [])));
    const mentioned = [...new Set(forms.flatMap(form => [...written((ts.isMethodSignature(form) ? form : form.type).type).matchAll(/\b[A-Z]\w+/g)].map(([type]) => type)).filter(type => linked.has(type)))];
    if (!docs[0]) problems.add(`${onto}.${name} has no comment.`);
    return [`#### ${name}`, ...forms.flatMap((form, i) => [`\`\`\`ts\n${signature(form)}\n\`\`\``, docs[i]]), options.join('\n'), mentioned.length ? `Gives ${mentioned.map(type => `[${code(type)}](#${anchor(type)})`).join(', ')}.` : ''].filter(Boolean).join('\n\n');
  }).join('\n\n');
}

/** The fields of an object that has methods too. */
const plainFields = node => membersOf(node).filter(member => (ts.isPropertySignature(member) && !ts.isFunctionTypeNode(member.type)) || ts.isGetAccessorDeclaration(member));

/** What a member of a union has beside `own`, each with its comment. */
const partsOf = (shape, own) => [
  ...shape.members.filter(each => each !== own && each.type.kind !== ts.SyntaxKind.NeverKeyword).map(each => {
    const comment = docFor(each);
    return `${code(`${each.name.text}${each.questionToken ? '?' : ''}: ${written(each.type)}`)}${comment ? `: ${comment}` : ''}`;
  }),
  ...shape.also.map(named),
];

/** What waits, what it has beside its `id`, how each is answered, and what each answer does. */
function waiting() {
  const source = declarationOf(exported.get(`${brand}Source`));
  const node = declarationOf(exported.get('WaitingItem'));
  const rows = unionOf(node).map(member => {
    const shape = shapeOf(member);
    const own = shape.members.find(each => each.name.text === 'kind');
    const kind = literalOf(own.type);
    const has = partsOf({ ...shape, members: shape.members.filter(each => each.name.text !== 'id') }, own);
    const method = `answer${kind.replace(/(^|-)(\w)/g, (_, __, letter) => letter.toUpperCase())}`;
    const form = membersOf(source).find(each => each.name?.text === method);
    if (!form) { problems.add(`WaitingItem: nothing answers '${kind}': the source has no ${method}.`); return [code(kind), '', '', '', '']; }
    const { text: answers } = form.parameters.find(({ name }) => name.text === 'answer')?.type?.typeName ?? {};
    const answer = answers && exported.get(answers);
    const said = answer ? listed(docOf(answer)) : new Map();
    for (const each of answer ? unionOf(declarationOf(answer)) ?? [] : []) if (!said.has(literalOf(each))) problems.add(`${answers}: nothing says what '${literalOf(each)}' means.`);
    const comment = commentOf(member).replace(new RegExp(`\\s*\`${method}\\([^\`]*\`[.;]?`), '');
    return [code(kind), cell(sentence(comment)), cell(has.join('<br>')), code(`${method}(id, …)`), cell([...said].map(([value, text]) => `${code(value)}: ${text}`).join(' '))];
  });
  return `${docOf(exported.get('WaitingItem'))}\n\n${table(['`kind`', 'What waits', 'It has, beside its `id`', 'Answered by', 'With'], rows)}`;
}

const isShown = new Set();
function section(level, name, title = TITLES[name] ?? name) {
  const symbol = exported.get(name);
  const node = symbol && declarationOf(symbol);
  if (!node || isShown.has(name)) return '';
  isShown.add(name);
  const head = `${'#'.repeat(level)} ${title}`;
  const doc = docOf(symbol);
  if (!doc) problems.add(`${name} has no comment.`);
  if (name === `${brand}SourceOptions` && unionOf(node)) {
    const choices = unionOf(node).map(member => declarationOf(exported.get(written(member))));
    return `${head}\n\n${cases(node, name)}\n\n${fields(choices[0], name, true, choices[1])}`;
  }
  if (name === `${brand}AutoOptions` || name === `${brand}ManualOptions`) return `${head}\n\n${doc} See [all options](#what-the-app-gives).`;
  if (unionOf(node)) return `${head}\n\n${cases(node, name)}`;
  const members = membersOf(node);
  if (members) {
    const isGiven = /Options$/.test(name);
    return [head, doc, members.length ? fields(node, name, isGiven) : ''].filter(Boolean).join('\n\n');
  }
  return [head, doc, `\`\`\`ts\ntype ${name} = ${written(node.type)}\n\`\`\``].filter(Boolean).join('\n\n');
}
function object(name, onto, title = TITLES[name] ?? name) {
  const node = declarationOf(exported.get(name));
  isShown.add(name);
  const own = plainFields(node).map(member => [code(member.name.text), cell(named(written(member.type))), cell(sentence(docFor(member)))]);
  return [`### ${title}`, docOf(exported.get(name)), own.length ? table(['Field', 'Type', 'What it is'], own) : '', methods(node, onto)].filter(Boolean).join('\n\n');
}
function valueSection([name, symbol]) {
  const forms = symbol.declarations.flatMap(node => {
    const value = ts.isVariableDeclaration(node) ? node.initializer : node;
    return value && (ts.isFunctionDeclaration(value) || ts.isArrowFunction(value)) ? [value] : [];
  }).filter((node, _, all) => all.length === 1 || !node.body);
  const calls = forms.map(node => `${name}(${node.parameters.map(written).join(', ')}): ${node.type ? written(node.type) : checker.typeToString(checker.getReturnTypeOfSignature(checker.getSignatureFromDeclaration(node)))}`);
  if (!calls.length && (symbol.flags & ts.SymbolFlags.BlockScopedVariable)) calls.push(`const ${name}: ${checker.typeToString(checker.getTypeOfSymbol(symbol), undefined, ts.TypeFormatFlags.NoTruncation)}`);
  if (!calls.length) return '';
  const doc = docOf(symbol);
  if (!doc) problems.add(`${name} has no comment.`);
  return `### ${name}\n\n\`\`\`ts\n${calls.join('\n')}\n\`\`\`\n\n${doc}`;
}

for (const [name, symbol] of exported) if (isType(symbol)) linked.add(name);
const values = [...exported].filter(([, symbol]) => !isType(symbol));
const first = exported.has(`${brand}AutoOptions`) ? `create${brand}Sources` : undefined;
const sources = [...values.filter(([name]) => name === first).map(valueSection), section(3, `${brand}SourceOptions`)].join('\n\n');
const lender = object(`${brand}Sources`, `${noun}s`);
const source = object(`${brand}Source`, 'source');
const agent = object(`${brand}Agent`, 'agent');
isShown.add('WaitingItem');
const questions = waiting();
const state = section(3, `${brand}SourceState`);
const page = [section(3, `${brand}PageState`), exported.has(`${brand}PageBinding`) ? object(`${brand}PageBinding`, 'binding') : ''].filter(Boolean).join('\n\n');
const rest = [...exported].filter(([name, symbol]) => isType(symbol) && !isShown.has(name)).map(([name]) => name).sort();
const isResult = name => /(Result|Decision|Answer|Refusal|Reason|Failure|Kind|Status|Unsaved|Mode|Downgrade|Record)$/.test(name);
const text = `<!-- Generated from the types by packages/liuli/scripts/source-doc.mjs; do not edit. -->

# The source

Everything of \`${packageName}/source\`, for Logic. The [README](../README.md) has whole programs; this page is for looking up.

A minor version may add reasons, codes, results and kinds of what waits: give a \`switch\` over them a \`default\`. What a method takes stays valid.

- [What the app gives](#what-the-app-gives) · [All of them](#all-of-them) · [One ${noun}](#one-${noun}) · [What waits](#what-waits) · [As an agent](#as-an-agent)
- [How it stands](#how-it-stands) · [Answers, results and reasons](#answers-results-and-reasons) · [Other functions](#other-functions) · [Other types](#other-types)

## Calls

${[sources, lender, source, `### What waits\n\n${questions}`, agent].join('\n\n')}

## How it stands

${[state, page].filter(Boolean).join('\n\n')}

## Answers, results and reasons

${rest.filter(isResult).map(name => section(3, name)).filter(Boolean).join('\n\n')}

## Other functions

${values.filter(([name]) => name !== first).map(valueSection).filter(Boolean).join('\n\n')}

## Other types

${rest.filter(name => !isResult(name)).map(name => section(3, name)).filter(Boolean).join('\n\n')}
`;

const headings = new Set([...text.matchAll(/^### (.+)$/gm)].map(([, name]) => name));
for (const name of exported.keys()) if (!headings.has(TITLES[name] ?? name)) problems.add(`${name} has no section in docs/source.md.`);
if (problems.size) {
  for (const problem of problems) console.error(problem);
  process.exit(1);
}
if (!args.includes('--check')) writeFileSync(target, text);
else if (!existsSync(target) || readFileSync(target, 'utf8') !== text) {
  console.error('docs/source.md is out of date: run `npm run generate`.');
  process.exit(1);
}
console.log(`docs/source.md: ${exported.size} exports.`);
