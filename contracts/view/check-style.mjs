// House style over the View contract: the published `api.json`, the generated declarations, the
// diagnostics' hints and the View docs. Each finding names its rule; the baseline lists findings
// that predate a rule, and an entry that no longer fires must be removed from it.
// `--write` regenerates the baseline; the default checks against it.
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { constantName, constantType, cssColorLists, physical, standardProps, hasParts, instants, statusDomains, pastOrProgressive, booleanVerb, british, britishIn, copiedLiterals, eventTense, facts, handlerResults, isStandardProp, kebab, kindParameters, nameFindings, sharedEvents, standardTypes, statuses, textChangeParameters, timeName, vocabularies, webNames, webTwins, words } from '../naming/rules.mjs';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
const baselinePath = join(root, 'contracts/view/style-baseline.json');
const read = path => readFileSync(join(root, path), 'utf8');
// `--api <file>` and `--declarations <file>` check another contract and print its findings as JSON:
// the checker's own test plants violations that way.
const option = name => { const at = process.argv.indexOf(name); return at > 0 ? process.argv[at + 1] : undefined; };
const planted = option('--api') !== undefined;
const api = JSON.parse(planted ? readFileSync(option('--api'), 'utf8') : read('packages/lingxia-view/api.json'));
const declarations = option('--declarations') ? readFileSync(option('--declarations'), 'utf8') : read('packages/lingxia-view/src/generated/authoring.d.ts');
// String-literal aliases, so a value check sees through `size: BadgeSize`.
const aliases = new Map([...declarations.matchAll(/^export type (\w+)(?:<[^>]*>)? = ([^;]*);/gm)].map(([, name, body]) => [name, body]));
const literalsOf = (type, depth = 0) => [
  ...[...type.matchAll(/"([^"]*)"/g)].map(match => match[1]),
  ...(depth < 3 ? [...type.matchAll(/\b([A-Z]\w*)\b/g)].flatMap(([, name]) => (aliases.has(name) && !standardTypes.has(name) && !copiedLiterals.has(name) ? literalsOf(aliases.get(name), depth + 1) : [])) : []),
];
// A type written as an alias's name reads as the alias's body.
const resolved = (type, depth = 0) => {
  const bare = type.replace(/\s*\|\s*undefined$/, '').replace(/^\((.*)\)$/, '$1').trim();
  return depth < 3 && aliases.has(bare) ? resolved(aliases.get(bare), depth + 1) : bare;
};

const rules = {
  'summary': 'every exported member, type, element and prop has a one-sentence summary',
  'one-doc-block': 'a declaration has at most one doc comment; a second one belongs to another declaration',
  'doc-refs': 'contract docs name no `*.md` file the package does not ship, and no platform gap ("not yet", "for now"): gaps go in the support table',
  'length-unit': '`px` is the only length-unit word; not "points", "logical pixels", "dp" or "pt"',
  'hint-contract': 'every tag and prop a diagnostic hint suggests exists in the contract',
  'ms-suffix': 'a duration in milliseconds is named `…Ms`; `timeStamp` and the `<video>` seconds are the registered web twins',
  'handler-shape': 'an `on<Event>` prop takes one parameter (text fields also pass TextChangeEvent to onChange) and returns `void`; a callback the element waits on is `<x>Action`, one parameter, returning `void | Promise<unknown>` (the suffix is reserved for such callbacks)',
  'handler-event': '`onChange`, `onChangeEnd` and `on<Prop>Change` for a prop of the element take the value; every other `on<X>` takes an exported `<X>Event` (or `<Element><X>Event`, or the shared type its table names) that is `TimeStamped`',
  'env-required': 'every `Env` member is always present',
  'hook-shape': 'a hook returns an object: never a tuple, never a Promise',
  'boolean-position': 'no boolean parameter past the first: a flag goes in an options object',
  'status-values': 'a resource `status` is one of idle, pending, streaming, done, failed, canceled, connecting, connected, closed',
  'literal-case': 'a string literal is kebab-case, unless it copies a standard (HTML, ARIA, CSS, SVG, Canvas, key names); an error reason is the camelCase id of the lx error registry it shares with Logic, and a `code` is UPPER_SNAKE',
  'kind-name': '`kind` names only a data discriminant, never a prop or a parameter',
  'content-slot': 'a <part>Content slot is typed as a child',
  'american': 'names, values and docs are American English: an editor shows the docs on hover',
  'event-tense': 'an `on<X>` is present tense, never past or -ing, unless it keeps a native event\'s name',
  'select-value': '`onSelect` is one choice and takes the bare value',
  'abbreviation': 'no abbreviations beyond min, max, ref, src, id, ms and the size scale',
  'concept': 'one word per concept',
  'bounds': 'a limit is `min<X>` or `max<X>`, never `<x>Min` or `<x>Max`',
  'test-id': 'the test id is `data-testid`, never `testId`',
  'id-casing': 'acronyms are words: `Id`, `Url`',
  'index-name': 'an event\'s number that names a place in a list ends in `Index`',
  'count': 'how many is `count` or `<noun>Count`; total is a sum of amounts',
  'direction': 'directions are `start`/`end`; a physical one is a listed exception',
  'vocabulary': '`size`, `tone` and `width` take the shared vocabularies',
  'label-string': '`label` and `<part>Label` are strings',
  'stale-exception': 'every listed exception still matches a name; remove one that does not',
  'constant-case': 'an exported constant value (a list, a number, a string) is UPPER_SNAKE; a namespace of functions is camelCase',
  'boolean-name': 'a boolean is a bare adjective or participle: `is`/`should` only on members copied from a web standard, `can<X>` only for a listed fact',
};

const findings = [];
const find = (rule, path) => findings.push(`${rule} ${path}`);

// Doc comments in the declarations, each with the declaration it sits on (`Type` or `Type.member`).
function docBlocks(text) {
  const lines = text.split('\n'), blocks = [];
  let top = null, depth = 0;
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    if (/^\s*\/\*\*/.test(line)) {
      let end = i;
      while (!lines[end].includes('*/')) end++;
      const close = lines[end].indexOf('*/', end === i ? lines[i].indexOf('/**') + 3 : 0);
      const doc = lines.slice(i, end).concat(lines[end].slice(0, close + 2)).join('\n');
      // Generated props carry their doc on the declaration's own line.
      const rest = lines[end].slice(close + 2);
      let next = end + 1;
      while (next < lines.length && !lines[next].trim()) next++;
      const target = rest.trim() ? rest : lines[next] ?? '';
      const named = target.match(/^export (?:declare )?(?:function|const|type|interface|class|namespace) (\w+)/);
      const member = target.match(/^\s*(?:readonly )?"?([\w-]+)"?\??\s*[:(<]/);
      const name = named ? named[1] : `${top ?? '?'}.${member ? member[1] : '?'}`;
      blocks.push({ doc, name, chained: !rest.trim() && /^\s*\/\*\*/.test(target) });
      i = end;
      continue;
    }
    const opened = line.match(/^export (?:declare )?(?:function|const|type|interface|class|namespace) (\w+)/);
    if (opened && depth === 0) top = opened[1];
    depth += (line.match(/\{/g) ?? []).length - (line.match(/\}/g) ?? []).length;
    if (depth < 0) depth = 0;
  }
  return blocks;
}
const blocks = docBlocks(declarations);

// summary
for (const member of api.members) if (!member.summary) find('summary', member.path);
for (const type of api.types) if (!type.summary) find('summary', type.name);
for (const element of api.elements) if (!element.summary) find('summary', `<${element.name}>`);
for (const prop of api.props) if (prop.variants.some(variant => !variant.doc)) find('summary', `prop ${prop.name}`);

// one-doc-block
blocks.forEach((block, at) => { if (block.chained) find('one-doc-block', blocks[at + 1]?.name ?? block.name); });

// doc-refs: what the package ships is its declarations and `api.json`.
const mdFile = /(?<![\w`])[\w./-]+\.md\b/;
const gap = /\b(?:do|does|is|are) not yet\b|\bnot yet (?:supported|available|implemented)\b|\bfor now\b/i;
const contractTexts = [
  ...blocks.map(block => [block.name, block.doc]),
  ...api.errors.flatMap(error => [[error.name, error.when ?? ''], [error.name, error.fix ?? '']]),
];
for (const [name, text] of contractTexts) {
  if (mdFile.test(text)) find('doc-refs', `${name}: ${text.match(mdFile)[0]}`);
  if (gap.test(text)) find('doc-refs', `${name}: ${text.match(gap)[0]}`);
}

// length-unit: counted per file, so a new use in a file with old ones still shows.
const unitWord = /\blogical (?:pixels?|points?|dp|pt)\b|\bdp\/pt\b|\b(?:in|of|per) (?:points|pixels)\b|\b\d+(?:\.\d+)? (?:points|pixels)\b|\bpoints per second\b|\b\d+(?:\.\d+)?\s?(?:dp|pt)\b/gi;
const comments = text => [...text.matchAll(/\/\*[\s\S]*?\*\/|\/\/[^\n]*/g)].map(match => match[0]).join('\n');
const markdown = dir => readdirSync(join(root, dir), { recursive: true })
  .filter(file => String(file).endsWith('.md')).map(file => join(dir, String(file)));
const unitSources = [
  ['packages/lingxia-view/src/generated/authoring.d.ts', comments(declarations)],
  ['packages/lingxia-view/api.json (errors)', api.errors.map(error => `${error.when} ${error.fix}`).join('\n')],
  ['packages/lingxia-view/src/style/hints.js', read('packages/lingxia-view/src/style/hints.js')],
  ...[...markdown('docs/view'), ...markdown('docs/skill/lxapp/view')].map(file => [file, read(file)]),
];
for (const [file, text] of unitSources) {
  const counts = new Map();
  for (const [word] of text.matchAll(unitWord)) {
    const key = word.toLowerCase().replace(/^\d+(?:\.\d+)?\s?/, 'N ');
    counts.set(key, (counts.get(key) ?? 0) + 1);
  }
  for (const [word, count] of counts) find('length-unit', `${file}: "${word}" ×${count}`);
}

// hint-contract: tags and props a hint tells the author to write.
const elementProps = new Map(api.elements.map(element => [element.name, new Set(element.props.map(prop => prop.name))]));
const commonProps = new Set(api.props.filter(prop => prop.variants.some(variant => variant.elements.includes('*'))).map(prop => prop.name));
const hints = read('packages/lingxia-view/src/style/hints.js').replace(/\/\*[\s\S]*?\*\/|\/\/[^\n]*/g, '');
for (const [, tag, attributes] of hints.matchAll(/<([A-Za-z][\w-]*)((?:\s+[^<>]*)?)>/g)) {
  if (tag === 'n') continue; // `<n>px`, a number placeholder
  const props = elementProps.get(tag);
  if (!props) { find('hint-contract', `<${tag}>`); continue; }
  const names = attributes.replace(/"[^"]*"|\{(?:[^{}]|\{[^{}]*\})*\}/g, '').match(/[\w-]+/g) ?? [];
  for (const name of names) if (!props.has(name) && !commonProps.has(name)) find('hint-contract', `<${tag} ${name}>`);
}
const renamed = hints.match(/const renamed = \{([^}]*)\}/)?.[1] ?? '';
for (const [, target] of renamed.matchAll(/:\s*'([^']+)'/g)) {
  if (!api.props.some(prop => prop.name === target)) find('hint-contract', `renamed → ${target}`);
}

// Exceptions met while checking; one never met is stale.
const used = new Set();
const standardType = name => standardTypes.has(name) && Boolean(used.add(`standardTypes ${name}`));

// Fields of every documented type, with the doc that says what they hold.
const fields = api.types.flatMap(type => (type.fields ?? []).map(field => ({ ...field, owner: type.name })));
const fieldDoc = field => `${field.summary} ${field.description}`;

// ms-suffix: a doc that gives the value in milliseconds, or a name that is a span of time.
const saysMs = /\bthis many milliseconds\b|^[^.]*:\s*milliseconds\b|\bin (?:ms|milliseconds)\b/i;
const blockDoc = new Map(blocks.map(block => [block.name, block.doc]));
const timed = (path, name, doc) => !/Ms$/.test(name) && !webTwins.has(name) && !webTwins.has(path) && !instants.has(path) && (timeName.test(name) || saysMs.test(doc));
for (const prop of api.props) {
  for (const variant of prop.variants) {
    if (/^number\b/.test(variant.type) && timed(prop.name, prop.name, variant.doc)) find('ms-suffix', `prop ${prop.name}`);
    for (const [, inner] of variant.type.matchAll(/(\w+)\??:\s*number\b/g)) {
      if (timed(`${prop.name}.${inner}`, inner, '')) find('ms-suffix', `prop ${prop.name}.${inner}`);
    }
  }
}
for (const field of fields) {
  const path = `${field.owner}.${field.name}`;
  if (/^number\b/.test(field.type) && timed(path, field.name, `${fieldDoc(field)} ${blockDoc.get(path) ?? ''}`)) find('ms-suffix', path);
}

// handler-shape
const parameters = type => {
  const match = type.match(/^\(([^]*)\)\s*=>\s*(.+)$/);
  if (!match) return null;
  let depth = 0, count = match[1].trim() ? 1 : 0;
  for (const char of match[1]) {
    if ('([{<'.includes(char)) depth++;
    else if (')]}>'.includes(char)) depth--;
    else if (char === ',' && depth === 0) count++;
  }
  return { count, returns: match[2].trim(), list: match[1] };
};
for (const prop of api.props) {
  const awaited = /[a-z]Action$/.test(prop.name);
  if (!awaited && !/^on[A-Z]/.test(prop.name)) continue;
  for (const variant of prop.variants) {
    const shape = parameters(variant.type);
    const returns = handlerResults.get(prop.name)?.[0] ?? (awaited ? 'void | Promise<unknown>' : 'void');
    const editor = prop.name === 'onChange' && shape?.list === textChangeParameters && variant.elements.every(tag => tag === 'input' || tag === 'textarea');
    if (shape && (shape.count !== (editor ? 2 : 1) || shape.returns !== returns)) { find('handler-shape', `prop ${prop.name}`); break; }
  }
}

// handler-event: the event type a handler's name gives, unless the name is a value callback.
const elementNames = { webview: 'WebView' };
const typeNamed = new Map(api.types.map(type => [type.name, type]));
const valueCallback = (name, elements) => {
  if (name === 'onChange' || name === 'onChangeEnd') return true;
  const written = name.match(/^on([A-Z]\w*)Change$/)?.[1];
  const prop = written && written[0].toLowerCase() + written.slice(1);
  return Boolean(prop) && elements.every(tag => elementProps.get(tag)?.has(prop));
};
for (const prop of api.props) {
  const awaited = /[a-z]Action$/.test(prop.name);
  if (!awaited && !/^on[A-Z]/.test(prop.name)) continue;
  for (const variant of prop.variants) {
    if (!awaited && valueCallback(prop.name, variant.elements)) continue;
    const named = variant.type.match(/^\(event: (\w+)\) =>/)?.[1];
    const base = awaited ? prop.name[0].toUpperCase() + prop.name.slice(1, -'Action'.length) : prop.name.slice(2);
    const expected = new Set([sharedEvents.get(prop.name)?.[0] ?? `${base}Event`,
      ...variant.elements.map(tag => `${elementNames[tag] ?? tag[0].toUpperCase() + tag.slice(1)}${base}Event`)]);
    const type = named && typeNamed.get(named);
    if (!type || !expected.has(named) || !type.fields?.some(field => field.name === 'timeStamp')) {
      find('handler-event', `prop ${prop.name} on ${variant.elements.join(', ')}`);
    }
  }
}

// env-required
for (const field of fields) if (field.owner === 'Env' && !field.required) find('env-required', `Env.${field.name}`);

// hook-shape
for (const member of api.members) {
  if (member.kind !== 'hook') continue;
  // `[T] extends [string] ? …` is a conditional type, not a tuple.
  if (member.signatures.some(signature => /^(?:readonly )?\[(?![^\]]*\]\s+extends\b)|^Promise</.test(signature.returns))) find('hook-shape', member.path);
}


// boolean-position
const booleanPast = list => {
  let depth = 0, index = 0, current = '';
  const parts = [];
  for (const char of list) {
    if ('([{<'.includes(char)) depth++;
    else if (')]}>'.includes(char)) depth--;
    if (char === ',' && depth === 0) { parts.push(current); current = ''; index++; continue; }
    current += char;
  }
  parts.push(current);
  return parts.slice(1).some(part => /:\s*boolean\s*$/.test(part.trim()));
};
for (const member of api.members) {
  for (const signature of member.signatures ?? []) {
    if (signature.parameters.slice(1).some(parameter => parameter.type === 'boolean')) { find('boolean-position', member.path); break; }
  }
}
for (const field of fields) {
  if (standardType(field.owner)) continue;
  const shape = parameters(field.type);
  if (shape && booleanPast(shape.list)) find('boolean-position', `${field.owner}.${field.name}`);
}

// Every slot an app writes or reads: props, type fields, function parameters and returns, and the
// fields of an inline object inside any of them. Props and `Props` fields named for HTML or ARIA keep them.
const standardSlot = (owner, name) => (owner === 'prop' || owner === 'Props') && isStandardProp(name);
const slots = [];
for (const prop of api.props) for (const variant of prop.variants) slots.push({ path: `prop ${prop.name}`, owner: 'prop', name: prop.name, type: variant.type, doc: variant.doc ?? '' });
for (const field of fields) if (!standardType(field.owner)) slots.push({ path: `${field.owner}.${field.name}`, owner: field.owner, name: field.name, type: field.type, doc: fieldDoc(field) });
for (const member of api.members) {
  if (standardType(member.path.split('.')[0])) continue;
  for (const signature of member.signatures ?? []) {
    for (const parameter of signature.parameters) slots.push({ path: `${member.path}(${parameter.name})`, owner: member.path, name: parameter.name, type: parameter.type, doc: '', parameter: true });
    if (signature.returns) slots.push({ path: `${member.path}()`, owner: member.path, name: '', type: signature.returns, doc: '', returns: true });
  }
}
for (const slot of [...slots]) {
  for (const [, body] of slot.type.matchAll(/\{([^{}]*)\}/g)) {
    for (const [, name, type] of body.matchAll(/(?:readonly )?([\w-]+)\??:\s*([^;]+)/g)) slots.push({ path: `${slot.path}.${name}`, owner: slot.path, name, type: type.trim(), doc: '' });
  }
}
const checked = slots.filter(slot => !standardSlot(slot.owner, slot.name) && !copiedLiterals.has(slot.path) && !(slot.name === 'name' && /Error$/.test(slot.owner)));

// literal-case and american over every value a slot takes, through aliases.
const literals = type => [...type.matchAll(/"([^"]*)"/g)].map(match => match[1]).filter(value => value && !kebab.test(value) && !/[`$]/.test(value));
for (const slot of checked) {
  const values = new Set(literalsOf(slot.type));
  for (const value of values) if (value && !kebab.test(value) && !/[`$]/.test(value)) find('literal-case', `${slot.path}: "${value}"`);
  for (const word of new Set(britishIn([...values].join(' ')))) find('american', `${slot.path}: "${word}" → ${british.get(word)}`);
}
// An alias that is a union of string literals only; mixed aliases are CSS values and prop-key lists.
for (const [, name, body] of declarations.matchAll(/^export type (\w+)(?:<[^>]*>)? = ([^;]*);/gm)) {
  if (standardType(name) || copiedLiterals.has(name) || !/^\s*"[^"]*"(?:\s*\|\s*"[^"]*")*\s*$/.test(body)) continue;
  for (const value of new Set(literals(body))) find('literal-case', `${name}: "${value}"`);
}


// ms-suffix over parameters and inline fields too.
for (const slot of checked) if (!slot.returns && /^number\b/.test(slot.type) && timed(slot.path, slot.name, slot.doc)) find('ms-suffix', slot.path);

// status-values: a slot named status or <x>Status, through aliases; a domain's own states are listed.
for (const slot of checked) {
  if (!/^status$|[a-z]Status$/.test(slot.name) || statusDomains.has(`${slot.owner}.${slot.name}`)) continue;
  for (const value of new Set(literalsOf(slot.type))) if (!statuses.has(value)) find('status-values', `${slot.path}: "${value}"`);
}

// kind-name: parameters named `kind`, each listed exception with why in the shared rules.
for (const member of api.members) {
  if (kindParameters.has(member.path)) continue;
  if ((member.signatures ?? []).some(signature => signature.parameters.some(parameter => parameter.name === 'kind'))) find('kind-name', member.path);
}


// boolean-name: what is, not what to do; can<X> and has<X> are listed.
const booleanish = type => /^(?:boolean\b|(?:Bind|Signal|ReadonlySignal)<boolean>)|\|\s*boolean\b/.test(resolved(type));
for (const slot of checked) {
  if (slot.returns || !booleanish(slot.type)) continue;
  const key = slot.owner === 'prop' ? slot.path : `${slot.owner}.${slot.name}`;
  if (booleanVerb.test(slot.name)) find('boolean-name', slot.path);
  else if (/^(?:can|has)[A-Z]/.test(slot.name)) {
    if (facts.has(key)) used.add(`facts ${key}`);
    else if (hasParts.has(key)) used.add(`hasParts ${key}`);
    else find('boolean-name', slot.path);
  }
}

// constant-case: a top-level value that is not a namespace.
for (const member of api.members)
  if (member.kind === 'property' && !member.path.includes('.') && constantType.test(member.type ?? '') && !constantName.test(member.path))
    find('constant-case', member.path);

// american: names, string values and the docs an editor shows.
for (const member of api.members) for (const word of new Set(britishIn(`${member.path} ${member.summary ?? ''} ${member.description ?? ''}`))) find('american', `${member.path}: ${word} → ${british.get(word)}`);
for (const type of api.types) for (const word of new Set(britishIn(`${type.name} ${type.summary ?? ''} ${type.description ?? ''}`))) find('american', `${type.name}: ${word} → ${british.get(word)}`);
for (const field of fields) for (const word of new Set(britishIn(`${field.name} ${field.type} ${fieldDoc(field)}`))) find('american', `${field.owner}.${field.name}: ${word} → ${british.get(word)}`);
for (const prop of api.props) for (const variant of prop.variants) for (const word of new Set(britishIn(`${prop.name} ${variant.type} ${variant.doc ?? ''} ${prop.summary ?? ''}`))) find('american', `prop ${prop.name}: ${word} → ${british.get(word)}`);
for (const block of blocks) for (const word of new Set(britishIn(block.doc))) find('american', `${block.name}: ${word} → ${british.get(word)}`);

// The names an app writes: props, type fields, members and their parameters, and type names.
const isNumber = type => /^number\b/.test(type ?? '');
const named = (path, name, type) => { if (webNames.has(path)) { used.add(`webNames ${path}`); return; } for (const [rule, message] of nameFindings(name, { number: isNumber(type), owner: path.split('.')[0] })) find(rule, `${path}: ${message}`); };
for (const prop of api.props) if (!isStandardProp(prop.name)) named(`prop ${prop.name}`, prop.name, prop.variants[0]?.type);
for (const field of fields) if (!standardType(field.owner) && !standardSlot(field.owner, field.name)) named(`${field.owner}.${field.name}`, field.name, field.type);
for (const type of api.types) if (!standardType(type.name)) named(type.name, type.name);
for (const member of api.members) {
  if (standardType(member.path)) continue;
  named(member.path, member.path.split('.').pop());
  for (const signature of member.signatures ?? []) for (const parameter of signature.parameters) named(`${member.path}(${parameter.name})`, parameter.name, parameter.type);
}

// event-tense and select-value.
for (const prop of api.props) {
  if (/^on[A-Z]/.test(prop.name) && pastOrProgressive(prop.name)) { if (eventTense.has(prop.name)) used.add(`eventTense ${prop.name}`); else find('event-tense', `prop ${prop.name}`); }
  if (prop.name === 'onSelect' && prop.variants.some(variant => /^\(\w+: \w+Event\)/.test(variant.type))) find('select-value', 'prop onSelect');
}

// direction, vocabulary, label-string, content-slot and kind, over every slot.
for (const slot of checked) {
  if (slot.returns) continue;
  const { path, name } = slot;
  const type = resolved(slot.type);
  const label = /(?:^l|.L)abel$/.test(name) && !/^(?:has|is|aria-)/.test(name);
  if (/=>/.test(type) && !label) continue;
  const values = literalsOf(slot.type);
  if (values.some(value => words(value).some(word => word === 'left' || word === 'right'))) find('direction', path);
  const vocabulary = vocabularies[name] ?? vocabularies[name.match(/[a-z](Size|Tone|Width)$/)?.[1].toLowerCase()];
  if (vocabulary && values.some(value => !vocabulary.has(value))) find('vocabulary', path);
  if (label && !/^(?:string|LocalizedString)\b|=> (?:string|LocalizedString)\b/.test(type)) find('label-string', path);
  if (/.Content$/.test(name) && !/\b(?:Child|ViewNode)\b/.test(type)) find('content-slot', path);
  if (name === 'kind' && (slot.owner === 'prop' || slot.parameter) && !kindParameters.has(slot.owner)) find('kind-name', path);
}

// Handlers and awaited callbacks that are type fields: the same shape and tense as props, through aliases.
for (const field of fields) {
  if (standardType(field.owner)) continue;
  const awaited = /[a-z]Action$/.test(field.name);
  if (!awaited && !/^on[A-Z]/.test(field.name)) continue;
  const shape = parameters(resolved(field.type));
  if (!shape) { if (awaited) find('handler-shape', `${field.owner}.${field.name}: not a callback`); continue; }
  if (shape.count > 1 || shape.returns !== (awaited ? 'void | Promise<unknown>' : 'void')) find('handler-shape', `${field.owner}.${field.name}`);
  if (!awaited && pastOrProgressive(field.name)) { if (eventTense.has(field.name)) used.add(`eventTense ${field.name}`); else find('event-tense', `${field.owner}.${field.name}`); }
}
// `<x>Action` is reserved for awaited callbacks.
for (const prop of api.props) if (/[a-z]Action$/.test(prop.name) && prop.variants.some(variant => !/=>/.test(resolved(variant.type)))) find('handler-shape', `prop ${prop.name}: not a callback`);

// american over every text file of the View package, its docs and its contract sources.
const textFiles = [...['packages/lingxia-view/src', 'packages/lingxia-view/compiler', 'docs/view', 'contracts/view'].flatMap(dir =>
  readdirSync(join(root, dir), { recursive: true }).map(file => join(dir, String(file))))]
  .filter(file => /\.(?:m?js|d\.ts|md|json)$/.test(file) && !file.endsWith('check-style.test.mjs'));
for (const file of textFiles) {
  const grayAllowed = cssColorLists.has(file);
  if (grayAllowed) used.add(`cssColorLists ${file}`);
  for (const word of new Set(britishIn(read(file)))) if (!(grayAllowed && british.get(word).startsWith('gray'))) find('american', `${file}: ${word} → ${british.get(word)}`);
}

// stale-exception: each listed exception the View owns still matches something.
for (const key of copiedLiterals.keys()) if (!typeNamed.has(key) && !fields.some(field => `${field.owner}.${field.name}` === key)) find('stale-exception', `copiedLiterals ${key}`);
for (const key of kindParameters.keys()) if (!api.members.some(member => member.path === key)) find('stale-exception', `kindParameters ${key}`);
for (const key of webTwins.keys()) if (!fields.some(field => field.name === key || `${field.owner}.${field.name}` === key)) find('stale-exception', `webTwins ${key}`);
for (const key of eventTense.keys()) if (!used.has(`eventTense ${key}`)) find('stale-exception', `eventTense ${key}`);
for (const key of webNames.keys()) if (!used.has(`webNames ${key}`)) find('stale-exception', `webNames ${key}`);
for (const key of standardTypes.keys()) if (!typeNamed.has(key) && !used.has(`standardTypes ${key}`)) find('stale-exception', `standardTypes ${key}`);
for (const key of facts.keys()) if ((key.includes('.') || key.startsWith('prop ')) && !used.has(`facts ${key}`)) find('stale-exception', `facts ${key}`);
for (const key of cssColorLists.keys()) if (!used.has(`cssColorLists ${key}`) || !britishIn(read(key)).some(word => british.get(word).startsWith('gray'))) find('stale-exception', `cssColorLists ${key}`);
for (const key of physical.keys()) if (typeNamed.has(key.split('.')[0]) && !fields.some(field => `${field.owner}.${field.name}` === key)) find('stale-exception', `physical ${key}`);
for (const key of standardProps.keys()) if (!api.props.some(prop => prop.name === key)) find('stale-exception', `standardProps ${key}`);
for (const key of hasParts.keys()) if (key.startsWith('prop ') && !used.has(`hasParts ${key}`)) find('stale-exception', `hasParts ${key}`);
for (const key of sharedEvents.keys()) if (!api.props.some(prop => prop.name === key)) find('stale-exception', `sharedEvents ${key}`);
// A prop still in preview is left out of api.json, so its exception is looked up in the schema.
const previewProps = new Set(Object.values(JSON.parse(read('contracts/view/schema.json')).elements).flatMap(element => Object.entries(element.props).filter(([, entry]) => entry.preview).map(([name]) => name)));
for (const key of handlerResults.keys()) if (!api.props.some(prop => prop.name === key) && !previewProps.has(key)) find('stale-exception', `handlerResults ${key}`);

const current = [...new Set(findings)].sort();
if (planted) {
  console.log(JSON.stringify(current));
  process.exit(0);
}
// Naming findings are fixed or listed with a reason in contracts/naming/rules.mjs, never baselined.
const namingRules = new Set(['ms-suffix', 'handler-shape', 'handler-event', 'boolean-position', 'status-values', 'literal-case', 'kind-name',
  'american', 'boolean-name', 'event-tense', 'select-value', 'abbreviation', 'concept', 'bounds', 'test-id', 'id-casing', 'index-name', 'count',
  'direction', 'vocabulary', 'label-string', 'content-slot', 'stale-exception', 'length-unit', 'constant-case']);
if (process.argv.includes('--write')) {
  const naming = current.filter(finding => namingRules.has(finding.slice(0, finding.indexOf(' '))));
  if (naming.length) {
    console.error(`View contract style: naming findings are never baselined; fix them or list a reasoned exception in contracts/naming/rules.mjs:\n  ${naming.join('\n  ')}`);
    process.exit(1);
  }
  const byRule = Object.fromEntries(Object.keys(rules).map(rule => [rule, current.filter(f => f.startsWith(`${rule} `)).map(f => f.slice(rule.length + 1))]));
  writeFileSync(baselinePath, `${JSON.stringify(byRule, null, 2)}\n`);
  console.log(`wrote ${relative(root, baselinePath)} (${current.length} findings)`);
  process.exit(0);
}

const baseline = JSON.parse(readFileSync(baselinePath, 'utf8'));
const baselinedNaming = Object.entries(baseline).filter(([rule, paths]) => namingRules.has(rule) && paths.length);
if (baselinedNaming.length) {
  console.error(`View contract style: the baseline holds naming findings (${baselinedNaming.map(([rule]) => rule).join(', ')}); naming is never baselined.`);
  process.exit(1);
}
const allowed = new Set(Object.entries(baseline).flatMap(([rule, paths]) => paths.map(path => `${rule} ${path}`)));
const fresh = current.filter(finding => !allowed.has(finding));
const stale = [...allowed].filter(finding => !current.includes(finding));
if (fresh.length) {
  console.error(`View contract style: ${fresh.length} new finding(s):`);
  for (const finding of fresh) {
    const rule = finding.slice(0, finding.indexOf(' '));
    console.error(`  ${finding.slice(rule.length + 1)}: ${rule}: ${rules[rule]}`);
  }
}
if (stale.length) console.error(`View contract style: fixed, so remove from contracts/view/style-baseline.json:\n  ${stale.join('\n  ')}`);
if (fresh.length || stale.length) process.exit(1);
console.log(`View contract style: ${api.members.length} members, ${api.types.length} types, ${api.props.length} props; ${current.length} baseline findings.`);
