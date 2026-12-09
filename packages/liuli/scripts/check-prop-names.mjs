#!/usr/bin/env node
// Liuli's public-name rule, checked over every name an app writes or reads through a public entry
// (each package `exports` entry other than `./internal/*`): props, item and option objects, hook
// options and results, callback parameters and string values.
//
//   node scripts/check-prop-names.mjs [--json] [package dir…]   default: core, charts and jinshu
//
// Prints findings grouped by rule clause as `file:line  Owner: message`; exits 1 when any is found.
// Its own test: `node --test scripts/check-prop-names.test.mjs`.
import { existsSync, readFileSync, readdirSync, realpathSync } from 'node:fs';
import { dirname, join, relative, resolve, sep } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import ts from 'typescript';

const liuli = resolve(dirname(fileURLToPath(import.meta.url)), '..');

// Facts Liuli reports; the closed list rule 3 allows.
const facts = new Set(['hasMore', 'hasMedia', 'takesFiles', 'canUndo', 'canRedo', 'canGoBack']);

// has<Part> names reviewed as "show or leave out a part the component draws". Adding one is a reviewed one-line diff.
export const hasParts = new Set([
  'hasAction',
  'hasAgentFeedback',
  'hasArea',
  'hasAvatarSpace',
  'hasButtons',
  'hasCancel',
  'hasChevron',
  'hasClear',
  'hasCloseButton',
  'hasCodeCopyButton',
  'hasCopyButton',
  'hasCount',
  'hasDisclosure',
  'hasEndDot',
  'hasEndLabel',
  'hasHours',
  'hasIcon',
  'hasLead',
  'hasLineGuides',
  'hasLineNumbers',
  'hasMeta',
  'hasMoreButton',
  'hasRequiredMark',
  'hasScale',
  'hasScales',
  'hasSearch',
  'hasSelectAll',
  'hasSite',
  'hasSpotlight',
  'hasSteppers',
  'hasTeams',
  'hasTime',
  'hasTimestamps',
  'hasTitle',
  'hasToolbar',
  'hasTooltip',
  'hasUpdateHighlights',
  'hasValueBubble',
  'hasWeekNumbers',
  'hasZero',
  'hasZoom',
]);

// Booleans that default to true outside has*/default*, by `Owner.name`, each with the clause that allows it.
export const defaultTrue = new Map([
  ['DialogProps.modal', 'rule 2 (e): Dialog modal'],
  ['MenuCheckboxData.keepOpen', 'rule 2 (e): a checkable menu row shows its change'],
  ['MenuRadioData.keepOpen', 'rule 2 (e): a checkable menu row shows its change'],
  ['JinshuEditorProps.confirmLeave', 'rule 2 (c): a safeguard'],
  ['JinshuSourceOptions.guardLargeAgentEdits', 'rule 2 (c): a safeguard'],
  ['GestureOptions.enabled', 'rule 2 (d): switches the hook'],
  ['PanZoomOptions.pan', 'rule 2 (d): switches one gesture'],
]);

// Event names that keep a native event's spelling.
export const eventTense = new Set([
  'onBlocked', // the View <webview> element's own event, passed through
]);

// Values that name a physical direction on purpose, each beside a logical one.
export const physical = new Map([
  ['SwipeEvent.direction', 'a swipe is a motion on the glass; `inline` gives it as start/end'],
]);

// Values outside the shared size/tone/width words, each a different axis the prop also has to say.
export const vocabularyExceptions = new Map([
  ['IconProps.size', '`inline` follows the surrounding text line'],
  ['ChartProps.size', '`content` hugs a plot that has its own height, the width word'],
  ['SkeletonProps.textSize', 'a text style from the type scale (body, title), not the size scale'],
  ['ListDetailProps.contentWidth', 'a reading measure (prose, wide), not stretch or hug'],
  ['JinshuViewProps.contentWidth', 'a reading measure (prose), as ListDetail\'s contentWidth'],
  ['SparklineProps.tone', '`series` takes the chart series color, as in a chart'],
  ['SpinnerProps.tone', '`on-media` says it sits on a photo or video'],
  ['PageControlProps.tone', '`on-media` says it sits on a photo or video'],
  ['CalloutBlock.tone', '`tip` is the Markdown alert type the stored block round-trips'],
]);

// British spellings an identifier or value must not use. Explicit words only: -ise is not a pattern.
const britishStems = {
  colour: 'color', centre: 'center', behaviour: 'behavior', grey: 'gray', favourite: 'favorite', honour: 'honor',
  neighbour: 'neighbor', flavour: 'flavor', labour: 'labor', rumour: 'rumor', humour: 'humor', armour: 'armor',
  harbour: 'harbor', vapour: 'vapor', odour: 'odor', catalogue: 'catalog', dialogue: 'dialog', analogue: 'analog',
  programme: 'program', licence: 'license', defence: 'defense', offence: 'offense', metre: 'meter', litre: 'liter',
  fibre: 'fiber', theatre: 'theater', calibre: 'caliber', sombre: 'somber', artefact: 'artifact', aluminium: 'aluminum',
  cheque: 'check', tyre: 'tire', mould: 'mold', storey: 'story', jewellery: 'jewelry', judgement: 'judgment',
  ageing: 'aging', manoeuvre: 'maneuver', enrol: 'enroll', fulfil: 'fulfill', instalment: 'installment', practise: 'practice',
  sceptic: 'skeptic', plough: 'plow', aeroplane: 'airplane', kerb: 'curb', cosy: 'cozy', whilst: 'while', amongst: 'among',
};
const britishInflected = {
  cancelled: 'canceled', cancelling: 'canceling', labelled: 'labeled', labelling: 'labeling', modelled: 'modeled',
  modelling: 'modeling', travelled: 'traveled', travelling: 'traveling', signalled: 'signaled', signalling: 'signaling',
  totalled: 'totaled', totalling: 'totaling', levelled: 'leveled', levelling: 'leveling', channelled: 'channeled',
  marshalled: 'marshaled', tunnelling: 'tunneling', focussed: 'focused', focussing: 'focusing', dialling: 'dialing',
  fuelled: 'fueled', grey: 'gray', greyed: 'grayed', greys: 'grays', analyse: 'analyze', analysed: 'analyzed',
  analysing: 'analyzing', paralyse: 'paralyze', catalogued: 'cataloged', centred: 'centered', centres: 'centers',
  centring: 'centering', coloured: 'colored', colouring: 'coloring', colours: 'colors', colourful: 'colorful',
  behaviours: 'behaviors', favourites: 'favorites', honoured: 'honored', neighbours: 'neighbors', neighbouring: 'neighboring',
  enrolment: 'enrollment', fulfilment: 'fulfillment', metres: 'meters', licences: 'licenses', judgements: 'judgments',
};
const iseVerbs = ['organ', 'recogn', 'initial', 'normal', 'optim', 'minim', 'maxim', 'summar', 'custom', 'priorit', 'synchron',
  'serial', 'deserial', 'visual', 'util', 'emphas', 'final', 'author', 'apolog', 'categor', 'memor', 'standard', 'special',
  'real', 'local', 'capital', 'character', 'symbol', 'token', 'sanit', 'stabil', 'personal', 'random', 'virtual', 'material',
  'central', 'general', 'internal', 'external', 'modern', 'polar', 'harmon', 'critic', 'theor', 'fantas', 'equal', 'neutral',
  'item', 'global', 'linear', 'factor', 'parameter', 'mobil', 'immobil', 'public'];
const british = new Map([...Object.entries(britishStems), ...Object.entries(britishInflected)]);
for (const stem of iseVerbs)
  for (const [gb, us] of [['ise', 'ize'], ['ised', 'ized'], ['ises', 'izes'], ['ising', 'izing'], ['isation', 'ization'], ['isations', 'izations'], ['iser', 'izer']])
    british.set(`${stem}${gb}`, `${stem}${us}`);
for (const [gb, us] of Object.entries(britishStems)) if (!british.has(`${gb}s`)) british.set(`${gb}s`, `${us}s`);

export const clauses = {
  prefix: 'rule 2: a boolean is a bare adjective or participle, no is/should/can prefix',
  hasPart: 'rule 3: has<X> only shows or leaves out a part the component draws (reviewed list)',
  hasSlot: 'rule 3: a part the app supplies is a slot; passing it is the switch',
  content: 'rule 6: *Content is reserved for slots typed Child',
  render: 'rule 6: a slot that takes data is render<Part>(data) => Child, or children',
  british: 'rule 12: American English',
  param: 'rule 5: a callback parameter is named for the value, never is*',
  internalExport: 'rule 13: internal state and context types are not exported',
  unexported: 'rule 13: every type named in a public prop is exported',
  defaultDoc: 'rule 2: every optional boolean has @default, or says what unset means',
  defaultTrue: 'rule 2: default true only for has<Part>, default<X>, or a listed exception',
  defaultCode: 'rule 2: @default matches the default the code writes',
  defaultSame: 'rule 2: one name, one default across Liuli, unless the component\'s doc states the exception ("Unlike …")',
  tense: 'rule 5: events are bare present tense, never past or -ing',
  direction: 'rule 11: directions are start/end, never left/right',
  kebab: 'rule 11: multi-word values are kebab-case',
  label: 'rule 9: <part>Label is a string, or a function of what it describes returning one',
  neverArm: 'rule 2: a `?: never` arm names a prop another arm has',
  initial: 'rule 4: initial<X> only names a one-off target; starting state is default<X>',
  concept: 'rule 12: one word per concept',
  abbreviation: 'rule 12: no abbreviations beyond min, max, ref, src, id, ms and the size scale',
  eventArgs: 'rule 5: an event receives one value or one <Name>Event; further context goes in a trailing details object',
  eventReturn: 'rule 5: on* returns void; a callback the component waits on is <verb>Action',
  count: 'rule 10: how many is count or <noun>Count; total is a sum of amounts',
  unionName: 'rule 11: each union is exported as <Component><Prop>',
  vocabulary: 'rule 11: size, tone and width take the shared vocabularies',
  ms: 'rule 10: a duration in milliseconds ends in Ms; media time in seconds keeps the web name, and an instant (epoch ms) is not a duration',
  bounds: 'rule 10: a limit is min<X> or max<X>, never <x>Min or <x>Max',
  testId: 'rule 12: the test id is the data-testid prop, never testId',
};

// Rule 11's shared vocabularies, by the union's name or the prop's.
const vocabularies = {
  size: new Set(['xs', 'sm', 'md', 'lg', 'xl', 'full']),
  tone: new Set(['neutral', 'info', 'success', 'warning', 'danger', 'accent', 'positive', 'negative']),
  width: new Set(['fill', 'content', 'full']),
};

// One word per concept: the word Liuli uses instead.
const concepts = new Map([['choose', 'select'], ['chooses', 'selects'], ['choosing', 'selecting'], ['chose', 'selected'], ['chosen', 'selected']]);
// Abbreviations, with the word to write. `ops` and `doc` are kept (owner 2026-12-08).
const abbreviations = new Map([
  ['attr', 'attribute'], ['attrs', 'attributes'], ['msg', 'message'], ['msgs', 'messages'], ['btn', 'button'], ['idx', 'index'],
  ['num', 'number'], ['val', 'value'], ['vals', 'values'], ['img', 'image'], ['opts', 'options'], ['opt', 'option'], ['ctx', 'context'],
  ['err', 'error'], ['evt', 'event'], ['elem', 'element'], ['prev', 'previous'], ['cur', 'current'], ['curr', 'current'],
  ['desc', 'description'], ['len', 'length'], ['pos', 'position'], ['str', 'string'], ['obj', 'object'], ['arr', 'array'],
  ['tmp', 'temporary'], ['cnt', 'count'], ['col', 'column'], ['cols', 'columns'], ['config', 'configuration'], ['auth', 'authorization'],
  ['init', 'initial'], ['dir', 'direction'], ['ts', 'timestamp'], ['res', 'result'],
  ['req', 'request'], ['cb', 'callback'], ['fn', 'function'],
]);
// A number named for time: a duration, delay or timeout, which ends in Ms when it is in milliseconds.
const timeName = /^(?:time|delta|duration|delay|timeout|interval)$|(?:Delay|After|Duration|Timeout|Interval)$/;
// initial<X> names that are one-off targets.
const initialTargets = new Set(['initialFocus']);

const words = text => text.replace(/([a-z0-9])([A-Z])/g, '$1 $2').replace(/([A-Z]+)([A-Z][a-z])/g, '$1 $2').split(/[\s_\-./:]+/).filter(Boolean).map(word => word.toLowerCase());
const britishIn = text => words(text).filter(word => british.has(word));
const wordsFrom = (text, table) => words(text).filter(word => table.has(word));

/** The packages' public entry files: every `exports` target that is TypeScript, `./internal/*` aside. */
export function entriesOf(dir) {
  const manifest = JSON.parse(readFileSync(join(dir, 'package.json'), 'utf8'));
  const out = [];
  for (const [key, target] of Object.entries(manifest.exports ?? {})) {
    if (key.startsWith('./internal/') || typeof target !== 'string' || !/\.tsx?$/.test(target)) continue;
    if (!target.includes('*')) {
      out.push({ entry: `${manifest.name}${key.slice(1)}`, file: resolve(dir, target) });
      continue;
    }
    const [head, tail] = target.split('*');
    const folder = resolve(dir, head.slice(0, head.lastIndexOf('/') + 1));
    const prefix = head.slice(head.lastIndexOf('/') + 1);
    if (!existsSync(folder)) continue;
    for (const name of readdirSync(folder).sort())
      if (name.startsWith(prefix) && name.endsWith(tail) && !name.slice(prefix.length, -tail.length).includes('.')) out.push({ entry: `${manifest.name}${key.slice(1).replace('*', name.slice(prefix.length, -tail.length))}`, file: join(folder, name) });
  }
  return out;
}

/**
 * Runs the rule over the packages in `dirs`. `compilerOptions` defaults to jinshu's tsconfig, whose
 * paths reach everything the three packages import. Returns `{ findings, ms }`.
 */
export function checkNames({ dirs = ['core', 'charts', 'jinshu'].map(name => join(liuli, name)), compilerOptions, base = liuli } = {}) {
  const started = performance.now();
  const entries = dirs.flatMap(dir => entriesOf(dir));
  let options = compilerOptions;
  if (!options) {
    const tsconfig = join(liuli, 'jinshu', 'tsconfig.json');
    options = ts.parseJsonConfigFileContent(JSON.parse(readFileSync(tsconfig, 'utf8')), ts.sys, dirname(tsconfig)).options;
  }
  const program = ts.createProgram([...new Set(entries.map(each => each.file))], { ...options, noEmit: true, skipLibCheck: true });
  const checker = program.getTypeChecker();
  // Real paths on both sides: TypeScript names a root by the path given and an import by its real path.
  const srcRoots = dirs.map(dir => realpathSync(resolve(dir, 'src')) + sep);
  const ownCache = new Map();
  const own = file => {
    if (!ownCache.has(file)) ownCache.set(file, existsSync(file) && srcRoots.some(root => realpathSync(file).startsWith(root)));
    return ownCache.get(file);
  };
  const underInternal = file => /[\\/]internal[\\/]/.test(file);
  const findings = [];
  const seen = new Set();
  const where = node => {
    const file = node.getSourceFile();
    const { line } = file.getLineAndCharacterOfPosition(node.getStart(file));
    return { file: relative(base, file.fileName).replaceAll('\\', '/'), line: line + 1 };
  };
  const report = (rule, node, owner, name, message) => {
    const at = where(node);
    const key = `${rule}|${at.file}|${at.line}|${name}`;
    if (seen.has(key)) return;
    seen.add(key);
    findings.push({ rule, clause: clauses[rule], ...at, owner, name, message });
  };

  const resolveAlias = symbol => {
    while (symbol && symbol.flags & ts.SymbolFlags.Alias) symbol = checker.getAliasedSymbol(symbol);
    return symbol;
  };

  // Every symbol any public entry exports, and where.
  const exported = new Map();
  // An exported alias of an internal alias (`type CandlestickRisingColor = ChartRisingColor`) exports its type.
  const exportedTypes = new Set();
  const roots = [];
  for (const { entry, file } of entries) {
    const source = program.getSourceFile(file);
    const moduleSymbol = source && checker.getSymbolAtLocation(source);
    if (!moduleSymbol) continue;
    for (const each of checker.getExportsOfModule(moduleSymbol)) {
      const symbol = resolveAlias(each);
      if (!symbol?.declarations?.length) continue;
      if (!exported.has(symbol)) exported.set(symbol, entry);
      if (symbol.flags & (ts.SymbolFlags.TypeAlias | ts.SymbolFlags.Interface)) exportedTypes.add(checker.getDeclaredTypeOfSymbol(symbol));
      roots.push({ symbol, entry, name: each.name });
    }
  }

  /** The nearest named declaration above a node, with the property chain inside it: `DialogProps.media`. */
  const ownerOf = node => {
    const chain = [];
    for (let at = node.parent; at; at = at.parent) {
      if ((ts.isPropertySignature(at) || ts.isPropertyDeclaration(at) || ts.isPropertyAssignment(at)) && at.name) chain.unshift(at.name.getText());
      if ((ts.isInterfaceDeclaration(at) || ts.isTypeAliasDeclaration(at) || ts.isClassDeclaration(at) || ts.isFunctionDeclaration(at) || ts.isVariableDeclaration(at)) && at.name) {
        chain.unshift(at.name.getText());
        break;
      }
    }
    return chain.join('.') || '(anonymous)';
  };

  const strip = type => (type.isUnion() ? type.types : [type]).filter(member => !(member.flags & (ts.TypeFlags.Undefined | ts.TypeFlags.Null | ts.TypeFlags.Void)));
  const isBooleanMember = member => !!(member.flags & (ts.TypeFlags.Boolean | ts.TypeFlags.BooleanLiteral));
  const isBoolean = type => {
    const members = strip(type);
    return members.length > 0 && members.every(isBooleanMember);
  };
  // A boolean, or a signal or binding of one (a hook result's `atEnd: ReadonlySignal<boolean>`).
  const isBooleanish = type => {
    if (isBoolean(type)) return true;
    const members = strip(type);
    if (members.length !== 1) return false;
    const args = members[0].aliasTypeArguments ?? (members[0].flags & ts.TypeFlags.Object && members[0].objectFlags & ts.ObjectFlags.Reference ? checker.getTypeArguments(members[0]) : []);
    const name = (members[0].aliasSymbol ?? members[0].symbol)?.name ?? '';
    return args.length === 1 && /Signal|Bind|Computed|State/.test(name) && isBoolean(args[0]);
  };
  const isNever = type => strip(type).length === 0 || strip(type).every(member => member.flags & ts.TypeFlags.Never);
  const referencesChild = node => {
    let found = false;
    const visit = each => {
      if (found) return;
      if (ts.isTypeReferenceNode(each) && /^(?:Child|JSX\.Element)$/.test(each.typeName.getText())) found = true;
      else ts.forEachChild(each, visit);
    };
    if (node) visit(node);
    return found;
  };
  const isChildType = type => {
    if (type.aliasSymbol?.name === 'Child') return true;
    return (type.isUnion() ? type.types : [type]).some(member => member.aliasSymbol?.name === 'Child' || (member.symbol?.name === 'Element' && member.symbol.parent?.name === 'JSX'));
  };
  const isStringish = type => strip(type).every(member => !!(member.flags & ts.TypeFlags.StringLike));
  const callSignatures = type => strip(type).flatMap(member => member.getCallSignatures());
  const jsdoc = node => {
    const tags = ts.getJSDocTags(node);
    const tag = tags.find(each => each.tagName.text === 'default');
    const text = ts.getJSDocCommentsAndTags(node).map(each => (ts.isJSDoc(each) ? ts.getTextOfJSDocComment(each.comment) ?? '' : '')).join(' ');
    return { tag: tag ? (ts.getTextOfJSDocComment(tag.comment) ?? '').trim() : undefined, text };
  };

  // Destructuring defaults over every own file: property declaration → the initializers the code writes.
  const written = new Map();
  for (const source of program.getSourceFiles()) {
    if (!own(source.fileName) || source.isDeclarationFile) continue;
    const visit = node => {
      if (ts.isObjectBindingPattern(node) && node.elements.some(each => each.initializer)) {
        const patternType = checker.getTypeAtLocation(node);
        for (const element of node.elements) {
          if (!element.initializer || element.dotDotDotToken) continue;
          const key = (element.propertyName ?? element.name).getText(source).replace(/^['"]|['"]$/g, '');
          for (const member of patternType.isUnion() ? patternType.types : [patternType]) {
            for (const declaration of checker.getPropertyOfType(member, key)?.declarations ?? []) {
              if (!written.has(declaration)) written.set(declaration, new Set());
              written.get(declaration).add(element.initializer.getText(source).replace(/\s+/g, ' '));
            }
          }
        }
      }
      ts.forEachChild(node, visit);
    };
    visit(source);
  }

  const defaultsByName = new Map();
  const leaked = new Set();
  const visited = new Set();

  const checkValue = (value, node, owner) => {
    for (const word of britishIn(value)) report('british', node, owner, `'${value}'`, `'${value}': ${word} → ${british.get(word)}`);
    if (words(value).some(word => word === 'left' || word === 'right') && !physical.has(owner)) report('direction', node, owner, `'${value}'`, `'${value}': use start/end`);
    if (/^[A-Za-z][A-Za-z0-9]*$/.test(value) && /[a-z][A-Z]/.test(value)) report('kebab', node, owner, `'${value}'`, `'${value}' → '${value.replace(/([a-z0-9])([A-Z])/g, '$1-$2').toLowerCase()}'`);
    else if (/^[a-z0-9]+(?:_[a-z0-9]+)+$/.test(value)) report('kebab', node, owner, `'${value}'`, `'${value}' → '${value.replaceAll('_', '-')}'`);
  };

  const checkName = (name, node, owner) => {
    for (const word of britishIn(name)) report('british', node, owner, name, `${name}: ${word} → ${british.get(word)}`);
    for (const word of wordsFrom(name, concepts)) report('concept', node, owner, name, `${name}: ${word} → ${concepts.get(word)}`);
    for (const word of wordsFrom(name, abbreviations)) report('abbreviation', node, owner, name, `${name}: ${word} → ${abbreviations.get(word)}`);
  };

  const checkLeak = (type, from, owner) => {
    const symbol = type.aliasSymbol ?? (type.flags & ts.TypeFlags.Object ? (type.objectFlags & ts.ObjectFlags.Reference ? type.target.symbol : type.symbol) : type.symbol);
    if (!symbol || symbol.name.startsWith('__')) return;
    const declaration = symbol.declarations?.[0];
    if (!declaration || !own(declaration.getSourceFile().fileName)) return;
    if (!(ts.isInterfaceDeclaration(declaration) || ts.isTypeAliasDeclaration(declaration) || ts.isClassDeclaration(declaration) || ts.isEnumDeclaration(declaration))) return;
    if (exported.has(symbol) || exportedTypes.has(type) || leaked.has(symbol)) return;
    leaked.add(symbol);
    const at = where(from);
    report('unexported', declaration, symbol.name, symbol.name, `${symbol.name} is named in public ${owner} (${at.file}:${at.line}) but no entry exports it`);
  };

  const checkSignature = (signature, owner, node, isCallback) => {
    for (const parameter of signature.getParameters()) {
      const declaration = parameter.valueDeclaration;
      const type = checker.getTypeOfSymbol(parameter);
      if (declaration && own(declaration.getSourceFile().fileName)) {
        const name = parameter.name;
        if (isCallback && /^(?:is|should|can)[A-Z]/.test(name) && !facts.has(name))
          report('param', declaration, owner, name, `${owner}(${name}): name the parameter for the value (${name.replace(/^(?:is|should|can)([A-Z])/, (_, c) => c.toLowerCase())})`);
        checkName(name, declaration, owner);
      }
      walk(type, `${owner}(${parameter.name})`, declaration ?? node);
    }
    walk(signature.getReturnType(), `${owner}()`, node);
  };

  const checkProperty = (property, ownerType) => {
    const declaration = property.valueDeclaration ?? property.declarations?.[0];
    if (!declaration || !own(declaration.getSourceFile().fileName)) return;
    const name = property.name;
    const type = checker.getTypeOfSymbol(property);
    if (isNever(type) && !(type.flags & ts.TypeFlags.Any)) return;
    const owner = ownerOf(declaration);
    const node = declaration.name ?? declaration;
    // A method signature's `type` is its return type, not the member's.
    const typeNode = ts.isPropertySignature(declaration) || ts.isPropertyDeclaration(declaration) ? declaration.type : undefined;
    const optional = !!(property.flags & ts.SymbolFlags.Optional);

    if (/^(?:is|should|can)[A-Z]/.test(name) && !facts.has(name) && isBooleanish(type))
      report('prefix', node, owner, name, `${name} → ${name.replace(/^(?:is|should|can)([A-Z])/, (_, c) => c.toLowerCase())}`);
    if (/^has[A-Z]/.test(name) && !facts.has(name) && !hasParts.has(name))
      report('hasPart', node, owner, name, `${name}: not a reviewed has<Part>; behaviour never uses has`);
    if (/^has[A-Z]/.test(name)) {
      const slot = name[3].toLowerCase() + name.slice(4);
      const sibling = ownerType && checker.getPropertyOfType(ownerType, slot);
      const siblingDeclaration = sibling?.valueDeclaration ?? sibling?.declarations?.[0];
      if (siblingDeclaration && (referencesChild(siblingDeclaration.type) || isChildType(checker.getTypeOfSymbol(sibling))))
        report('hasSlot', node, owner, name, `${name} beside the slot ${slot}: passing ${slot} is the switch`);
    }
    if (/.Content$/.test(name) && !referencesChild(typeNode))
      report('content', node, owner, name, `${name}: typed ${typeNode ? typeNode.getText() : checker.typeToString(type)}, not Child`);
    if (/^on[A-Z]/.test(name) && /(?:ed|ing)$/.test(name) && !eventTense.has(name))
      report('tense', node, owner, name, `${name}: past tense or -ing`);
    if (/^on[A-Z]/.test(name))
      for (const signature of callSignatures(type)) {
        const parameters = signature.getParameters();
        if (parameters.length > 1 && !(parameters.length === 2 && parameters[1].name === 'details'))
          report('eventArgs', node, owner, name, `${name}(${parameters.map(each => each.name).join(', ')})`);
        const returns = signature.getReturnType();
        if (!(returns.flags & (ts.TypeFlags.Void | ts.TypeFlags.Undefined)))
          report('eventReturn', node, owner, name, `${name} returns ${checker.typeToString(returns)}`);
      }
    if (timeName.test(name) && !/Ms$/.test(name) && strip(type).every(member => member.flags & ts.TypeFlags.NumberLike) && !/\bseconds?\b|\bepoch\b/i.test(jsdoc(declaration).text))
      report('ms', node, owner, name, `${name} → ${name}Ms`);
    if (/[a-z](?:Min|Max)$/.test(name))
      report('bounds', node, owner, name, `${name} → ${name.slice(-3).toLowerCase()}${name[0].toUpperCase()}${name.slice(1, -3)}`);
    if (name === 'testId')
      report('testId', node, owner, name, 'testId → data-testid');
    if (/^initial[A-Z]/.test(name) && !initialTargets.has(name))
      report('initial', node, owner, name, `${name} → default${name.slice(7)}`);
    if (/^total[A-Z]\w*s$/.test(name) && strip(type).every(member => member.flags & ts.TypeFlags.NumberLike))
      report('count', node, owner, name, `${name} → ${name[5].toLowerCase()}${name.slice(6, -1)}Count`);
    const bare = typeNode && ts.isParenthesizedTypeNode(typeNode) ? typeNode.type : typeNode;
    if (inProps && bare && ts.isUnionTypeNode(bare) && bare.types.filter(each => ts.isLiteralTypeNode(each) && ts.isStringLiteral(each.literal)).length >= 2)
      report('unionName', node, owner, name, `${name}: inline ${bare.getText()}; export it as a named union`);
    if (/(?:^l|.L)abel$/.test(name) && !/^(?:is|has)[A-Z]/.test(name)) {
      const ok = strip(type).every(member => member.flags & ts.TypeFlags.StringLike || member.getCallSignatures().some(signature => isStringish(signature.getReturnType())));
      if (!ok) report('label', node, owner, name, `${name}: typed ${typeNode ? typeNode.getText() : checker.typeToString(type)}`);
    }
    if (name !== 'children' && !/^render[A-Z]/.test(name)) {
      const signatures = callSignatures(type);
      if (signatures.length && signatures.every(signature => isChildType(signature.getReturnType())))
        report('render', node, owner, name, `${name}: a function returning Child → render${name[0].toUpperCase()}${name.slice(1)}`);
    }
    checkName(name, node, owner);

    if (isBoolean(type) && strip(type).length === 2) {
      const { tag, text } = jsdoc(declaration);
      const codes = written.get(declaration);
      if (optional && tag === undefined && !/\bunset\b|\bnot set\b|\bleft out\b|\bomitted\b|\bwithout it\b|\bby default\b/i.test(text))
        report('defaultDoc', node, owner, name, `${name}: no @default${codes ? ` (the code writes ${[...codes].join(', ')})` : ''}, and the doc does not say what unset means`);
      // Without a tag, the code's initializer or the prose ("Default `true`.") says it.
      const prose = /\bdefaults?(?: to)?:? `?true`?/i.test(text);
      const value = tag ?? (codes?.size === 1 ? [...codes][0] : prose ? 'true' : undefined);
      if (value !== undefined && /^true\b/.test(value) && !hasParts.has(name) && !/^default[A-Z]/.test(name) && !facts.has(name) && !defaultTrue.has(`${owner}.${name}`))
        report('defaultTrue', node, owner, name, `${name}: defaults to true${tag === undefined ? (prose ? ' (in prose)' : ' (in code)') : ''}`);
      if (tag !== undefined && /^(?:true|false)$/.test(tag) && codes) {
        const literal = [...codes].filter(code => /^(?:true|false)$/.test(code));
        if (literal.length && !literal.includes(tag)) report('defaultCode', node, owner, name, `${name}: @default ${tag} but the code writes ${literal.join(', ')}`);
      }
      if (tag === undefined && codes && [...codes].includes('true') && optional)
        report('defaultCode', node, owner, name, `${name}: the code defaults it to true without @default true`);
      const effective = tag !== undefined ? (/^true$/.test(tag) ? 'true' : /^false$/.test(tag) ? 'false' : undefined) : codes?.size === 1 && /^(?:true|false)$/.test([...codes][0]) ? [...codes][0] : optional ? 'false' : undefined;
      // A doc that states the exception ("Unlike Popover's, …") keeps that default out of the comparison.
      if (effective && optional && !/^default[A-Z]/.test(name) && !/\bunlike\b/i.test(text)) {
        if (!defaultsByName.has(name)) defaultsByName.set(name, []);
        defaultsByName.get(name).push({ value: effective, node, owner });
      }
    }
    // The written type keeps its alias, which `?` would drop into a bare union.
    walk(typeNode ? checker.getTypeFromTypeNode(typeNode) : type, `${owner}.${name}`, node);
  };

  const neverArms = new Map();
  let inProps = false;
  // A `?: never` arm only shuts out a prop another arm takes; one naming no live prop is left over.
  function checkNeverArms(union) {
    const members = union.types.filter(member => member.flags & (ts.TypeFlags.Object | ts.TypeFlags.Intersection));
    if (members.length < 2) return;
    const live = new Set();
    const arms = [];
    // By declaration: in `Own & (A | B)` one property merges Own's live declaration with an arm's `never`.
    for (const member of members)
      for (const property of checker.getPropertiesOfType(member))
        for (const declaration of property.declarations ?? []) {
          if (!own(declaration.getSourceFile().fileName)) continue;
          if (declaration.type?.kind === ts.SyntaxKind.NeverKeyword) arms.push({ property, declaration });
          else live.add(property.name);
        }
    for (const { property, declaration } of arms) {
      if (!neverArms.has(declaration)) neverArms.set(declaration, false);
      if (live.has(property.name)) neverArms.set(declaration, true);
    }
  }

  function walk(type, owner, from, position = true) {
    if (!type) return;
    if (type.flags & (ts.TypeFlags.TypeParameter | ts.TypeFlags.Any | ts.TypeFlags.Unknown | ts.TypeFlags.Never)) return;
    if (type.flags & ts.TypeFlags.StringLiteral) {
      checkValue(type.value, type.aliasSymbol?.declarations?.[0] ?? from, owner);
      return;
    }
    if (position) checkLeak(type, from, owner);
    if (visited.has(type)) return;
    visited.add(type);
    if (type.aliasTypeArguments) for (const argument of type.aliasTypeArguments) walk(argument, owner, from);
    if (type.isUnion()) {
      const at = type.aliasSymbol?.declarations?.[0];
      const vocabulary = /(?:^|[a-z])(Size|Tone|Width)$|^(size|tone|width)$/.exec(type.aliasSymbol?.name ?? owner.split('.').pop());
      if (vocabulary) {
        const allowed = vocabularies[(vocabulary[1] ?? vocabulary[2]).toLowerCase()];
        for (const member of type.types)
          if (member.flags & ts.TypeFlags.StringLiteral && !allowed.has(member.value) && !vocabularyExceptions.has(owner))
            report('vocabulary', at && own(at.getSourceFile().fileName) ? at : from, owner, `'${member.value}'`, `'${member.value}' is not a ${(vocabulary[1] ?? vocabulary[2]).toLowerCase()} (${[...allowed].join(' ')})`);
      }
      for (const member of type.types) walk(member, owner, at && own(at.getSourceFile().fileName) ? at : from, position);
      checkNeverArms(type);
      return;
    }
    if (!(type.flags & (ts.TypeFlags.Object | ts.TypeFlags.Intersection))) return;
    if (type.flags & ts.TypeFlags.Object && type.objectFlags & ts.ObjectFlags.Reference) for (const argument of checker.getTypeArguments(type)) walk(argument, owner, from);
    for (const signature of [...type.getCallSignatures(), ...type.getConstructSignatures()]) checkSignature(signature, owner, from, true);
    for (const info of checker.getIndexInfosOfType(type)) walk(info.type, owner, from);
    for (const property of checker.getPropertiesOfType(type)) checkProperty(property, type);
  }

  const internalExports = new Map();
  for (const { symbol, entry, name } of roots) {
    const declaration = symbol.declarations[0];
    const file = declaration.getSourceFile().fileName;
    if (!own(file)) continue;
    if (underInternal(file)) {
      if (!internalExports.has(declaration)) internalExports.set(declaration, { name, entries: [] });
      internalExports.get(declaration).entries.push(entry);
    }
    const at = declaration.name ?? declaration;
    // Rule 11's named unions are about component props: a props type, or a component's parameter.
    inProps = /Props$/.test(name) || (/^[A-Z]/.test(name) && !!(symbol.flags & ts.SymbolFlags.Function));
    checkName(name, at, name);
    // A recipe entry's names are part names an app reads to restyle; only their spelling is the rule's.
    if (entry.endsWith('/recipe')) {
      const parts = type => {
        for (const property of checker.getPropertiesOfType(type)) {
          const part = property.valueDeclaration;
          if (!part || !own(part.getSourceFile().fileName)) continue;
          checkName(property.name, part.name ?? part, ownerOf(part));
          parts(checker.getTypeOfSymbol(property));
        }
      };
      if (symbol.flags & ts.SymbolFlags.Variable) parts(checker.getTypeOfSymbol(symbol));
      continue;
    }
    if (symbol.flags & (ts.SymbolFlags.TypeAlias | ts.SymbolFlags.Interface | ts.SymbolFlags.Enum)) walk(checker.getDeclaredTypeOfSymbol(symbol), name, at, false);
    if (symbol.flags & ts.SymbolFlags.Value) {
      const type = checker.getTypeOfSymbol(symbol);
      // A context and the state it carries are how parts talk to each other, not an app's names.
      if (type.symbol?.name === 'Context' && type.objectFlags & ts.ObjectFlags.Reference) {
        report('internalExport', at, name, name, `${name} is a context, exported by ${entry}`);
        for (const member of strip(checker.getTypeArguments(type)[0] ?? type)) {
          const state = member.aliasSymbol ?? member.symbol;
          const stateDeclaration = state?.declarations?.[0];
          if (stateDeclaration && own(stateDeclaration.getSourceFile().fileName) && exported.has(state))
            report('internalExport', stateDeclaration.name ?? stateDeclaration, state.name, state.name, `${state.name} is the state ${name} carries, exported by ${exported.get(state)}`);
        }
      }
      const signatures = type.getCallSignatures();
      if (signatures.length) for (const signature of signatures) checkSignature(signature, name, at, false);
      else walk(type, name, at);
    }
  }
  for (const [declaration, answered] of neverArms)
    if (!answered) report('neverArm', declaration.name ?? declaration, ownerOf(declaration), declaration.name.getText(), `${declaration.name.getText()}?: never, but no arm takes ${declaration.name.getText()}`);
  for (const [declaration, { name, entries: through }] of internalExports)
    report('internalExport', declaration.name ?? declaration, name, name, `${name} is declared under internal/ but exported by ${through.join(', ')}`);

  for (const [name, uses] of defaultsByName) {
    const values = new Set(uses.map(use => use.value));
    if (values.size < 2) continue;
    const summary = [...values].map(value => `${value}: ${[...new Set(uses.filter(use => use.value === value).map(use => use.owner))].join(', ')}`).join('; ');
    for (const use of uses) report('defaultSame', use.node, use.owner, name, `${name} defaults to ${use.value} here; across Liuli ${summary}`);
  }

  const order = Object.keys(clauses);
  findings.sort((a, b) => order.indexOf(a.rule) - order.indexOf(b.rule) || a.file.localeCompare(b.file) || a.line - b.line || a.name.localeCompare(b.name));
  return { findings, ms: Math.round(performance.now() - started) };
}

export function format(findings) {
  const lines = [];
  for (const rule of Object.keys(clauses)) {
    const group = findings.filter(each => each.rule === rule);
    if (!group.length) continue;
    lines.push(`${clauses[rule]} (${group.length})`);
    for (const each of group) lines.push(`  ${each.file}:${each.line}  ${each.owner}: ${each.message}`);
    lines.push('');
  }
  return lines.join('\n');
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const args = process.argv.slice(2);
  const dirs = args.filter(arg => !arg.startsWith('--')).map(arg => resolve(arg));
  const { findings, ms } = checkNames(dirs.length ? { dirs } : {});
  if (args.includes('--json')) console.log(JSON.stringify({ ms, findings }, null, 2));
  else {
    if (findings.length) console.log(format(findings));
    console.log(`${findings.length} finding${findings.length === 1 ? '' : 's'} in ${ms} ms`);
  }
  process.exitCode = findings.length ? 1 : 0;
}
