// House style over the View contract: the published `api.json`, the generated declarations, the
// diagnostics' hints and the View docs. Each finding names its rule; the baseline lists findings
// that predate a rule, and an entry that no longer fires must be removed from it.
// `--write` regenerates the baseline; the default checks against it.
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
const baselinePath = join(root, 'contracts/view/style-baseline.json');
const read = path => readFileSync(join(root, path), 'utf8');
const api = JSON.parse(read('packages/lingxia-view/api.json'));
const declarations = read('packages/lingxia-view/src/generated/authoring.d.ts');

const rules = {
  'summary': 'every exported member, type, element and prop has a one-sentence summary',
  'one-doc-block': 'a declaration has at most one doc comment; a second one belongs to another declaration',
  'doc-refs': 'contract docs name no `*.md` file the package does not ship, and no platform gap ("not yet", "for now"): gaps go in the support table',
  'length-unit': '`px` is the only length-unit word; not "points", "logical pixels", "dp" or "pt"',
  'hint-contract': 'every tag and prop a diagnostic hint suggests exists in the contract',
  'ms-suffix': 'a duration in milliseconds is named `…Ms`; `timeStamp` and the `<video>` seconds are the registered web twins',
  'handler-shape': 'an `on<Event>` prop takes exactly one parameter and returns `void`; a callback the element waits on is `<x>Action`, one parameter, returning `void | Promise<unknown>` (the suffix is reserved for such callbacks)',
  'handler-event': '`onChange`, `onChangeEnd` and `on<Prop>Change` for a prop of the element take the value; every other `on<X>` takes an exported `<X>Event` (or `<Element><X>Event`, or the shared type its table names) that is `TimeStamped`',
  'env-required': 'every `Env` member is always present',
  'hook-shape': 'a hook returns an object: never a tuple, never a Promise',
  'boolean-position': 'no boolean parameter past the first: a flag goes in an options object',
  'status-values': 'a resource `status` is one of idle, pending, streaming, done, failed, canceled, connecting, connected, closed',
  'literal-case': 'a string literal is kebab-case, unless it copies a standard (HTML, ARIA, CSS, SVG, Canvas, key names); an error reason is the camelCase id of the lx error registry it shares with Logic, and a `code` is UPPER_SNAKE',
  'kind-name': '`kind` names only a data discriminant, never a parameter',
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
  ...[...markdown('docs/view'), ...markdown('docs/skill/lxapp/gpu')].map(file => [file, read(file)]),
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

// Fields of every documented type, with the doc that says what they hold.
const fields = api.types.flatMap(type => (type.fields ?? []).map(field => ({ ...field, owner: type.name })));
const fieldDoc = field => `${field.summary} ${field.description}`;

// ms-suffix: a doc that gives the value in milliseconds, or a name that is a span of time.
const saysMs = /\bthis many milliseconds\b|^[^.]*:\s*milliseconds\b|\bin (?:ms|milliseconds)\b/i;
const timeName = /^(?:time|delta|duration|delay|timeout|interval)$|(?:Delay|After|Duration|Timeout|Interval)$/;
const webTwins = new Set(['timeStamp', 'Video.currentTime', 'Video.duration', 'VideoMetadata.duration', 'LoadedMetadataEvent.duration']);
const blockDoc = new Map(blocks.map(block => [block.name, block.doc]));
const timed = (path, name, doc) => !/Ms$/.test(name) && !webTwins.has(name) && !webTwins.has(path) && (timeName.test(name) || saysMs.test(doc));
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
    if (shape && (shape.count !== 1 || shape.returns !== (awaited ? 'void | Promise<unknown>' : 'void'))) { find('handler-shape', `prop ${prop.name}`); break; }
  }
}

// handler-event: the event type a handler's name gives, unless the name is a value callback.
const sharedEvents = {
  onFocus: 'FocusChangeEvent', onBlur: 'FocusChangeEvent',
  onPlay: 'VideoEvent', onPlaying: 'VideoEvent', onWaiting: 'VideoEvent', onEnded: 'VideoEvent',
  onTimeUpdate: 'VideoTimeEvent', onSeeked: 'VideoTimeEvent',
  // The web's `PointerEvent` and `WheelEvent` have other shapes.
  onPointer: 'PointerInputEvent', onWheel: 'WheelInputEvent',
};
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
    const expected = new Set([sharedEvents[prop.name] ?? `${base}Event`,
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

// Members copied from a web standard keep its names, literals and argument order.
const standardTypes = /^(?:Canvas|TextMetrics|Path2D|ImageData|DOMMatrix|EditorKeyName|EditingKeyName|KeyCommand|ArrowChord|KeyLetter|BackgroundGradient|VectorPath|Style|AbortSignal)/;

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
  if (standardTypes.test(field.owner)) continue;
  const shape = parameters(field.type);
  if (shape && booleanPast(shape.list)) find('boolean-position', `${field.owner}.${field.name}`);
}

// status-values
const statuses = new Set(['idle', 'pending', 'streaming', 'done', 'failed', 'canceled', 'connecting', 'connected', 'closed']);
const typeTexts = [...api.types.map(type => [type.name, type.text ?? '']), ...fields.map(field => [`${field.owner}.${field.name}`, `status: ${field.name === 'status' ? field.type : ''}`])];
for (const [name, text] of typeTexts) {
  for (const [, union] of text.matchAll(/\bstatus\??:\s*((?:"[^"]+"\s*\|?\s*)+)/g)) {
    for (const [, value] of union.matchAll(/"([^"]+)"/g)) if (!statuses.has(value)) find('status-values', `${name}: "${value}"`);
  }
}

// literal-case: props and type fields; standards copied verbatim are exempt.
const standardProps = /^(?:aria-|role$|autoComplete$|inputMode$|enterKeyHint$|autoCapitalize$|closedBy$|type$|dir$|keys$|chord$)/;
const kebab = /^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$|^[A-Z0-9_]+$/;
const literals = type => [...type.matchAll(/"([^"]*)"/g)].map(match => match[1]).filter(value => value && !kebab.test(value) && !/[`$]/.test(value));
for (const prop of api.props) {
  if (standardProps.test(prop.name)) continue;
  for (const value of new Set(prop.variants.flatMap(variant => literals(variant.type)))) find('literal-case', `prop ${prop.name}: "${value}"`);
}
// Literals copied verbatim from elsewhere, each with why.
const copiedLiterals = new Set([
  // SVG's gradientUnits values.
  'VectorGradient.units',
  // The camelCase ids of the lx error registry, shared with Logic.
  'VideoErrorReason',
  // CSS's system colour keywords.
  'SystemColor',
]);
for (const field of fields) {
  // An error's `name` is the ECMAScript / DOMException one (`AbortError`, `TimeoutError`).
  if (standardTypes.test(field.owner) || standardProps.test(field.name) || (field.name === 'name' && /Error$/.test(field.owner)) || copiedLiterals.has(`${field.owner}.${field.name}`)) continue;
  for (const value of new Set(literals(field.type))) find('literal-case', `${field.owner}.${field.name}: "${value}"`);
}
// An alias that is a union of string literals only; mixed aliases are CSS values and prop-key lists.
for (const [, name, body] of declarations.matchAll(/^export type (\w+)(?:<[^>]*>)? = ([^;]*);/gm)) {
  if (standardTypes.test(name) || copiedLiterals.has(name) || !/^\s*"[^"]*"(?:\s*\|\s*"[^"]*")*\s*$/.test(body)) continue;
  for (const value of new Set(literals(body))) find('literal-case', `${name}: "${value}"`);
}

// kind-name: parameters named `kind`, each listed exception with why.
const kindParameters = new Set([
  // Logic's `lx.device.haptics(kind)` and its `HapticKind`, which View re-exports; the name never appears at a call site.
  'haptics',
]);
for (const member of api.members) {
  if (kindParameters.has(member.path)) continue;
  if ((member.signatures ?? []).some(signature => signature.parameters.some(parameter => parameter.name === 'kind'))) find('kind-name', member.path);
}

// boolean-name: the facts a `can<X>` may state, each a capability the device has or lacks.
const facts = new Set(['Env.canDock']);
const booleanNamed = (path, name, type) => {
  if (!/^boolean\b/.test(type)) return;
  if (/^(?:is|should)[A-Z0-9]/.test(name) || (/^can[A-Z]/.test(name) && !facts.has(path))) find('boolean-name', path);
};
for (const field of fields) if (!standardTypes.test(field.owner)) booleanNamed(`${field.owner}.${field.name}`, field.name, field.type);
for (const prop of api.props) for (const variant of prop.variants) booleanNamed(`prop ${prop.name}`, prop.name, variant.type);

const current = [...new Set(findings)].sort();
if (process.argv.includes('--write')) {
  const byRule = Object.fromEntries(Object.keys(rules).map(rule => [rule, current.filter(f => f.startsWith(`${rule} `)).map(f => f.slice(rule.length + 1))]));
  writeFileSync(baselinePath, `${JSON.stringify(byRule, null, 2)}\n`);
  console.log(`wrote ${relative(root, baselinePath)} (${current.length} findings)`);
  process.exit(0);
}

const baseline = JSON.parse(readFileSync(baselinePath, 'utf8'));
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
