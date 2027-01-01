#!/usr/bin/env node
// Liuli's public-name rule, checked over every name an app writes or reads through a public entry
// (each package `exports` entry other than `./internal/*`): props, item and option objects, hook
// options and results, callback parameters and string values.
//
//   node scripts/check-prop-names.mjs [--json] [package dir…]   default: core, charts, jinshu and huaping
//
// Prints findings grouped by rule clause as `file:line  Owner: message`; exits 1 when any is found.
// Its own test: `node --test scripts/check-prop-names.test.mjs`.
import { existsSync, readFileSync, readdirSync, realpathSync } from 'node:fs';
import { dirname, join, relative, resolve, sep } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import ts from 'typescript';
import { copiedLiterals, pastOrProgressive, placeWords, booleanVerb, british, defaultTrue, hasParts, initialTargets, vocabularyExceptions, britishIn, eventTense, facts as sharedFacts, formatTypes, instants, isStandardProp, kebab, kindParameters, nameFindings, physical, standardTypes, statusDomains, statuses, textChangeParameters, timeName, vocabularies, webTwins, words } from '../../../contracts/naming/rules.mjs';

const liuli = resolve(dirname(fileURLToPath(import.meta.url)), '..');

// Facts Liuli reports; the closed list rule 1 allows.
// The facts a has<X>/can<X>/takes<X> may state, each listed with why in the shared rules.
const facts = new Set([...sharedFacts.keys()].filter(name => !name.includes('.') && !name.startsWith('prop ')));




export const clauses = {
  prefix: 'rule 1: a boolean is a bare adjective or participle, never a verb (show, enable, allow) or is/should, and can<X> only for a listed fact',
  hasPart: 'rule 1: has<X> only shows or leaves out a part the component draws (reviewed list)',
  hasSlot: 'rule 8: a part the app supplies is a slot; passing it is the switch',
  content: 'rule 8: *Content is reserved for slots typed Child',
  render: 'rule 8: a slot that takes data is render<Part>(data) => Child, or children',
  british: 'rule 7: American English',
  param: 'rule 2: a callback parameter is named for the value, never is*',
  internalExport: 'rule 9: internal state and context types are not exported',
  unexported: 'rule 9: every type named in a public prop is exported',
  defaultDoc: 'rule 1: every optional boolean has @default, or says what unset means',
  defaultTrue: 'rule 1: default true only for has<Part>, default<X>, or a listed exception',
  defaultCode: 'rule 1: @default matches the default the code writes',
  defaultSame: 'rule 9: one name, one default across Liuli, unless the component\'s doc states the exception ("Unlike …")',
  tense: 'rule 2: events are bare present tense, never past or -ing',
  direction: 'rule 6: directions are start/end, never left/right, in values and names',
  kebab: 'rule 5: multi-word values are kebab-case',
  label: 'rule 8: <part>Label is a string, or a function of what it describes returning one',
  neverArm: 'rule 9: a `?: never` arm names a prop another arm has',
  initial: 'rule 9: initial<X> only names a one-off target; starting state is default<X>',
  concept: 'rule 7: one word per concept',
  abbreviation: 'rule 7: no abbreviations beyond min, max, ref, src, id, ms and the size scale',
  eventArgs: 'rule 2: an event receives one named value or one <X>Event that has timeStamp; further context goes in a trailing details object',
  eventReturn: 'rule 2: on* returns void; a callback the component waits on is <verb>Action',
  count: 'rule 4: how many is count or <noun>Count; total is a sum of amounts',
  unionName: 'rule 9: each union is exported as <Component><Prop>',
  vocabulary: 'rule 6: size, tone and width take the shared vocabularies',
  ms: 'rule 4: a duration in milliseconds ends in Ms; media time in seconds keeps the web name, and an instant (epoch ms) is not a duration',
  bounds: 'rule 4: a limit is min<X> or max<X>, never <x>Min or <x>Max',
  testId: 'rule 7: the test id is the data-testid prop, never testId',
  select: 'rule 2: onSelect is one choice and takes the bare value; onSelectionChange is an editor\'s text selection',
  status: 'rule 5: a resource status is one of the shared status words',
  britishDoc: 'rule 7: American English in public docs too: an editor shows them on hover',
  britishText: 'rule 7: American English in every file a person reads: docs, examples, messages and comments',
  idCasing: 'rule 7: acronyms are words: Id, Url',
  index: 'rule 4: an event\'s number that names a place in a list ends in Index',
  action: 'rule 3: <x>Action is a callback the component waits on: at most one value, returning void or a Promise',
  kind: 'rule 6: kind names only a data discriminant, never a parameter',
  staleException: 'every listed exception still matches a name; remove one that does not',
};

// The rules on how a name or a value is written, which a file format's own types are free of.
const writtenRules = new Set(['prefix', 'direction', 'kebab', 'unionName', 'status', 'idCasing']);

const isFactIn = (used, name) => facts.has(name) && Boolean(used.add(`facts ${name}`));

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
// A type written inline, `{…}`, alone or inside Readonly<…>, an intersection or a union.
function inlineObject(node) {
  if (!node) return false;
  if (ts.isTypeLiteralNode(node)) return true;
  if (ts.isParenthesizedTypeNode(node) || ts.isTypeOperatorNode(node)) return inlineObject(node.type);
  if (ts.isUnionTypeNode(node) || ts.isIntersectionTypeNode(node)) return node.types.some(inlineObject);
  if (ts.isTypeReferenceNode(node) && ['Readonly', 'Partial', 'Required'].includes(node.typeName.getText())) return (node.typeArguments ?? []).some(inlineObject);
  return false;
}

export function checkNames({ dirs, compilerOptions, base = liuli } = {}) {
  // Stale exceptions are only knowable over every package.
  const whole = !dirs;
  dirs ??= ['core', 'charts', 'jinshu', 'huaping'].map(name => join(liuli, name));
  const used = new Set();
  const isFact = name => isFactIn(used, name);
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
    const type = `${at.file.split('/')[0]}.${owner.split('.')[0]}`;
    if (writtenRules.has(rule) && formatTypes.has(type)) return void used.add(`formatTypes ${type}`);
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
    if (words(value).some(word => word === 'left' || word === 'right') && !(physical.has(owner) && used.add(`physical ${owner}`))) report('direction', node, owner, `'${value}'`, `'${value}': use start/end`);
    if (/^[A-Za-z][\w -]*$/.test(value) && !kebab.test(value)) report('kebab', node, owner, `'${value}'`, `'${value}' → '${words(value).join('-')}'`);
  };

  const ruleIds = { 'test-id': 'testId', 'id-casing': 'idCasing', 'index-name': 'index' };
  const checkName = (name, node, owner, type) => {
    for (const word of britishIn(name)) report('british', node, owner, name, `${name}: ${word} → ${british.get(word)}`);
    const number = !!type && strip(type).length > 0 && strip(type).every(member => member.flags & ts.TypeFlags.NumberLike);
    if (isStandardProp(name)) return;
    for (const [rule, message] of nameFindings(name, { number, owner })) report(ruleIds[rule] ?? rule, node, owner, name, `${name}: ${message}`);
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
        if (isCallback && /^(?:is|should|can)[A-Z]/.test(name) && !isFact(name))
          report('param', declaration, owner, name, `${owner}(${name}): name the parameter for the value (${name.replace(/^(?:is|should|can)([A-Z])/, (_, c) => c.toLowerCase())})`);
        checkName(name, declaration, owner, type);
        if (timeName.test(name) && !/Ms$/.test(name) && strip(type).every(member => member.flags & ts.TypeFlags.NumberLike) && !webTwins.has(name))
          report('ms', declaration, owner, name, `${owner}(${name}): a duration in milliseconds ends in Ms`);
        if (name === 'kind') {
          if (kindParameters.has(owner)) used.add(`kindParameters ${owner}`);
          else report('kind', declaration, owner, name, `${owner}(kind): name the parameter for what it picks`);
        }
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

    if ((booleanVerb.test(name) || /^can[A-Z]/.test(name)) && !isFact(name) && (isBooleanish(type) || strip(type).some(member => member.flags & ts.TypeFlags.BooleanLike)))
      report('prefix', node, owner, name, `${name}: say what is, not what to do`);
    if (name === 'kind' && /(?:Props|Options)$/.test(owner))
      report('kind', node, owner, name, `${owner}.kind: a prop or option says what it picks; kind is a data discriminant`);
    if (/^has[A-Z]/.test(name) && !isFact(name) && !(hasParts.has(name) && used.add(`hasParts ${name}`)))
      report('hasPart', node, owner, name, `${name}: not a reviewed has<Part>; behavior never uses has`);
    if (/^has[A-Z]/.test(name)) {
      const slot = name[3].toLowerCase() + name.slice(4);
      const sibling = ownerType && checker.getPropertyOfType(ownerType, slot);
      const siblingDeclaration = sibling?.valueDeclaration ?? sibling?.declarations?.[0];
      if (siblingDeclaration && (referencesChild(siblingDeclaration.type) || isChildType(checker.getTypeOfSymbol(sibling))))
        report('hasSlot', node, owner, name, `${name} beside the slot ${slot}: passing ${slot} is the switch`);
    }
    if (/.Content$/.test(name) && !referencesChild(typeNode))
      report('content', node, owner, name, `${name}: typed ${typeNode ? typeNode.getText() : checker.typeToString(type)}, not Child`);
    if (/^on[A-Z]/.test(name) && pastOrProgressive(name) && !(eventTense.has(name) && used.add(`eventTense ${name}`)))
      report('tense', node, owner, name, `${name}: past tense or -ing`);
    if (/^on[A-Z]/.test(name))
      for (const signature of callSignatures(type)) {
        const parameters = signature.getParameters();
        const textChange = name === 'onChange' && owner === 'TextInputBinding' &&
          parameters.map(each => each.valueDeclaration?.getText()).join(', ') === textChangeParameters;
        if (parameters.length > 1 && !textChange && !(parameters.length === 2 && parameters[1].name === 'details'))
          report('eventArgs', node, owner, name, `${name}(${parameters.map(each => each.name).join(', ')})`);
        // The payload is a named value, or a time-stamped <X>Event; an inline object is neither.
        const payload = parameters[0] && strip(checker.getTypeOfSymbol(parameters[0]))[0];
        if (parameters[0] && inlineObject(parameters[0].valueDeclaration?.type))
          report('eventArgs', node, owner, name, `${name}(${parameters[0].name}: ${checker.typeToString(payload)}): name the value's type, or pass an <X>Event`);
        else if (payload && payload.flags & ts.TypeFlags.Object && !payload.getCallSignatures().length && !checker.isArrayType(payload)) {
          const typeName = payload.aliasSymbol?.name ?? payload.getSymbol()?.name ?? '';
          const event = /Event$/.test(typeName);
          // An <X>Event's own fields are checked where it is declared.
          if (!event)
            for (const field of payload.getProperties())
              if (placeWords.has(field.name) && checker.getTypeOfSymbol(field).flags & ts.TypeFlags.NumberLike)
                report('index', node, owner, field.name, `${name}: ${field.name} names a place in a list; end it in Index`);
          if (event && !payload.getProperty('timeStamp')) report('eventArgs', node, owner, name, `${name}: ${typeName} has no timeStamp`);
          else if (!event && parameters[0].name === 'event') report('eventArgs', node, owner, name, `${name}(event: ${typeName}): an event's type is <X>Event`);
        }
        const returns = signature.getReturnType();
        if (!(returns.flags & (ts.TypeFlags.Void | ts.TypeFlags.Undefined)))
          report('eventReturn', node, owner, name, `${name} returns ${checker.typeToString(returns)}`);
      }
    if (timeName.test(name) && !/Ms$/.test(name) && strip(type).every(member => member.flags & ts.TypeFlags.NumberLike) && !webTwins.has(name) && !webTwins.has(`${owner}.${name}`) && !(instants.has(`${owner}.${name}`) && used.add(`instants ${owner}.${name}`)))
      report('ms', node, owner, name, `${name} → ${name}Ms`);
    if (/[a-z]Action$/.test(name) && !callSignatures(type).length)
      report('action', node, owner, name, `${name}: not a callback; the suffix is reserved for one the component waits on`);
    if (/[a-z]Action$/.test(name))
      for (const signature of callSignatures(type)) {
        const returns = strip(signature.getReturnType());
        const ok = returns.every(member => member.flags & (ts.TypeFlags.Void | ts.TypeFlags.Undefined) || member.getSymbol()?.name === 'Promise');
        if (signature.getParameters().length > 1 || !ok) report('action', node, owner, name, `${name}(${signature.getParameters().map(each => each.name).join(', ')}) returns ${checker.typeToString(signature.getReturnType())}`);
      }
    if (name === 'onSelect')
      for (const signature of callSignatures(type)) {
        const first = signature.getParameters()[0];
        const named = first && checker.getTypeOfSymbol(first).getSymbol()?.name;
        if (named && /Event$/.test(named)) report('select', node, owner, name, `onSelect(${first.name}: ${named}): pass the value`);
      }
    const isStatus = /^status$|[a-z]Status$/.test(name);
    if (isStatus && statusDomains.has(`${owner}.${name}`)) used.add(`statusDomains ${owner}.${name}`);
    else if (isStatus)
      for (const member of strip(type)) if (member.isStringLiteral() && !statuses.has(member.value)) report('status', node, owner, `'${member.value}'`, `${name} '${member.value}': not a shared status word`);
    for (const word of new Set(britishIn(jsdoc(declaration).text))) report('britishDoc', node, owner, name, `${name} doc: ${word} → ${british.get(word)}`);
    if (/^initial[A-Z]/.test(name) && !(initialTargets.has(name) && used.add(`initialTargets ${name}`)))
      report('initial', node, owner, name, `${name} → default${name.slice(7)}`);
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
    checkName(name, node, owner, type);

    if (isBoolean(type) && strip(type).length === 2) {
      const { tag, text } = jsdoc(declaration);
      const codes = written.get(declaration);
      if (optional && tag === undefined && !/\bunset\b|\bnot set\b|\bleft out\b|\bomitted\b|\bwithout it\b|\bby default\b/i.test(text))
        report('defaultDoc', node, owner, name, `${name}: no @default${codes ? ` (the code writes ${[...codes].join(', ')})` : ''}, and the doc does not say what unset means`);
      // Without a tag, the code's initializer or the prose ("Default `true`.") says it.
      const prose = /\bdefaults?(?: to)?:? `?true`?/i.test(text);
      const value = tag ?? (codes?.size === 1 ? [...codes][0] : prose ? 'true' : undefined);
      if (value !== undefined && /^true\b/.test(value) && !hasParts.has(name) && !/^default[A-Z]/.test(name) && !isFact(name) && !(defaultTrue.has(`${owner}.${name}`) && used.add(`defaultTrue ${owner}.${name}`)))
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
    // A View type copied from a web standard keeps that standard's values (`'ArrowLeft'`).
    const alias = type.aliasSymbol?.declarations?.[0];
    if (alias && !own(alias.getSourceFile().fileName) &&
        (standardTypes.has(type.aliasSymbol.name) || copiedLiterals.has(type.aliasSymbol.name))) return;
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
          if (member.flags & ts.TypeFlags.StringLiteral && !allowed.has(member.value) && !(vocabularyExceptions.has(owner) && used.add(`vocabularyExceptions ${owner}`)))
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
    // Rule 9's named unions are about component props: a props type, or a component's parameter.
    inProps = /Props$/.test(name) || (/^[A-Z]/.test(name) && !!(symbol.flags & ts.SymbolFlags.Function));
    checkName(name, at, name);
    for (const word of new Set(britishIn(ts.getJSDocCommentsAndTags(declaration).map(each => (ts.isJSDoc(each) ? ts.getTextOfJSDocComment(each.comment) ?? '' : '')).join(' ')))) report('britishDoc', at, name, name, `${name} doc: ${word} → ${british.get(word)}`);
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

  // Every text file of the packages; the whole run adds the gallery and Liuli's catalogue in i18n/.
  const textRoots = whole ? [...dirs, join(liuli, 'gallery'), join(liuli, '..', '..', 'i18n', 'liuli')] : dirs;
  for (const root of textRoots) {
    for (const file of readdirSync(root, { recursive: true }).map(String)) {
      if (!/\.(?:tsx?|mjs|md|json)$/.test(file) || /(?:^|\/)(?:node_modules|dist|test-results|\.[^/]+)\//.test(file)) continue;
      readFileSync(join(root, file), 'utf8').split('\n').forEach((text, index) => {
        for (const word of new Set(britishIn(text)))
          findings.push({ rule: 'britishText', clause: clauses.britishText, file: relative(base, join(root, file)), line: index + 1, owner: file, name: word, message: `${word} → ${british.get(word)}` });
      });
    }
  }

  if (whole) {
    const rulesFile = relative(base, resolve(liuli, '../../contracts/naming/rules.mjs'));
    const stale = (table, keys) => { for (const key of keys) if (!used.has(`${table} ${key}`)) findings.push({ rule: 'staleException', clause: clauses.staleException, file: rulesFile, line: 1, owner: table, name: key, message: `${table}: ${key} matches nothing` }); };
    // View's own entries are the View checker's to find.
    const viewTypes = new Set(JSON.parse(readFileSync(resolve(liuli, '../lingxia-view/api.json'), 'utf8')).types.map(type => type.name));
    stale('physical', [...physical.keys()].filter(key => !viewTypes.has(key.split('.')[0])));
    stale('statusDomains', statusDomains.keys());
    stale('hasParts', [...hasParts.keys()].filter(key => !key.startsWith('prop ')));
    stale('defaultTrue', defaultTrue.keys());
    stale('vocabularyExceptions', vocabularyExceptions.keys());
    stale('initialTargets', initialTargets.keys());
    stale('facts', facts);
    stale('instants', instants.keys());
    stale('formatTypes', formatTypes.keys());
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
