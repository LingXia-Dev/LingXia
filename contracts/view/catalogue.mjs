// The View API catalogue for tools: `packages/lingxia-view/api.json`, read by `lingxia api`.
// Elements and their props, the hooks, functions and types `@lingxia/view` exports, error codes,
// style keys and Tailwind families, all derived from the contract generation.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { elementStyle, loadDependency, packageRoot } from './schema.mjs';
import { elementFacts, refusals, shown } from './docs.mjs';

const ts = (await loadDependency('typescript')).default;

const SCHEMA = 1;
const AUTHORING = 'src/generated/authoring.d.ts';
const INDEX = 'src/index.d.ts';

const flat = text => text.replace(/\s+/g, ' ').trim();
// The first sentence; a period inside a code span or before a lower-case word does not end it.
function summary(text) {
  const prose = flat(text);
  let inCode = false;
  for (let i = 0; i < prose.length; i++) {
    if (prose[i] === '`') inCode = !inCode;
    else if (!inCode && '.!?'.includes(prose[i]) && (i + 1 === prose.length || (prose[i + 1] === ' ' && !/[a-z(`]/.test(prose[i + 2] ?? ''))))
      return prose.slice(0, i + 1);
  }
  return prose;
}

function jsdoc(node) {
  const docs = ts.getJSDocCommentsAndTags(node).filter(ts.isJSDoc);
  const text = docs.map(doc => ts.getTextOfJSDocComment(doc.comment) ?? '').join('\n').trim();
  const examples = docs.flatMap(doc => doc.tags ?? []).filter(tag => tag.tagName.text === 'example')
    .map(tag => (ts.getTextOfJSDocComment(tag.comment) ?? '').replace(/```\w*\n?|```/g, '').trim());
  return { text, examples };
}

const exported = node => node.modifiers?.some(m => m.kind === ts.SyntaxKind.ExportKeyword);

/** Exported functions, values, interfaces, aliases and classes of one declaration file. */
function declarations(fileName, text) {
  const file = ts.createSourceFile(fileName, text, ts.ScriptTarget.ES2022, true);
  const line = node => `${fileName}:${file.getLineAndCharacterOfPosition(node.getStart(file)).line + 1}`;
  const out = { functions: new Map(), values: [], types: [], reexports: {}, exports: [] };
  const fn = (prefix, node) => {
    const name = `${prefix}${node.name.text}`;
    const params = node.parameters.map(p => ({ name: p.name.getText(file).replace(/^\.\.\./, '...'), type: p.type ? flat(p.type.getText(file)) : 'unknown', required: !p.questionToken && !p.initializer }));
    const generics = node.typeParameters ? `<${node.typeParameters.map(p => flat(p.getText(file))).join(', ')}>` : '';
    const returns = node.type ? flat(node.type.getText(file)) : 'void';
    const { text: doc, examples } = jsdoc(node);
    const signature = { text: `${node.name.text}${generics}(${node.parameters.map(p => flat(p.getText(file))).join(', ')}): ${returns}`, parameters: params, returns, doc, examples, source: line(node) };
    if (!out.functions.has(name)) out.functions.set(name, []);
    out.functions.get(name).push(signature);
  };
  const fields = members => members.flatMap(member => {
    if (!member.name || ts.isComputedPropertyName(member.name)) return [];
    const { text } = jsdoc(member);
    const name = member.name.getText(file).replace(/^"|"$/g, '');
    let type;
    if (ts.isMethodSignature(member) || ts.isMethodDeclaration(member)) {
      type = `(${member.parameters.map(p => flat(p.getText(file))).join(', ')}) => ${member.type ? flat(member.type.getText(file)) : 'void'}`;
    } else if (ts.isPropertySignature(member) || ts.isPropertyDeclaration(member)) {
      type = member.type ? flat(member.type.getText(file)) : 'unknown';
    } else return [];
    return [{ name, type, required: !member.questionToken, summary: summary(text), description: text }];
  });
  for (const node of file.statements) {
    if (ts.isExportDeclaration(node) && node.moduleSpecifier && node.exportClause && ts.isNamedExports(node.exportClause)) {
      for (const element of node.exportClause.elements) out.reexports[element.name.text] = node.moduleSpecifier.text;
      continue;
    }
    if (!exported(node)) continue;
    if (node.name) out.exports.push(node.name.text);
    else if (ts.isVariableStatement(node)) out.exports.push(...node.declarationList.declarations.map(d => d.name.getText(file)));
    if (ts.isFunctionDeclaration(node) && node.name) fn('', node);
    else if (ts.isModuleDeclaration(node) && node.body && ts.isModuleBlock(node.body)) {
      // `t.plain`, `t.rich`; a namespace of types (`StyleGroup`) is not an API member.
      for (const inner of node.body.statements) if (ts.isFunctionDeclaration(inner) && inner.name) fn(`${node.name.text}.`, inner);
    } else if (ts.isVariableStatement(node)) {
      for (const declaration of node.declarationList.declarations)
        out.values.push({ name: declaration.name.getText(file), type: declaration.type ? flat(declaration.type.getText(file)) : 'unknown', ...jsdoc(node), source: line(node) });
    } else if (ts.isInterfaceDeclaration(node) || ts.isClassDeclaration(node)) {
      const heritage = (node.heritageClauses ?? []).filter(clause => clause.token === ts.SyntaxKind.ExtendsKeyword)
        .flatMap(clause => clause.types.map(type => type.expression.getText(file)));
      const { text } = jsdoc(node);
      out.types.push({ name: node.name.text, kind: ts.isClassDeclaration(node) ? 'class' : 'interface', summary: summary(text), description: text, fields: fields(node.members), heritage, source: line(node) });
    } else if (ts.isTypeAliasDeclaration(node)) {
      const { text } = jsdoc(node);
      out.types.push({ name: node.name.text, kind: 'type', summary: summary(text), description: text, text: flat(node.type.getText(file)), fields: [], heritage: [], source: line(node) });
    }
  }
  return out;
}

function memberKind(name) {
  if (/^use[A-Z]/.test(name)) return 'hook';
  if (/^[A-Z]/.test(name)) return 'component';
  return 'function';
}

/** The value props a binding gives its element, as the generated `*Props` union types them. */
function bindingProps(binding) {
  if (!binding) return [];
  const { type, event, end, pair, changeEvent } = binding;
  const prop = (name, propType, doc) => ({ name, type: propType, required: false, doc });
  const both = `readonly [${type}, ${type}]`;
  const payload = pair ? `${type} | ${both}` : type;
  return [
    prop('bind', pair ? `Local<${type}> | Local<${both}>` : `Local<${type}>`, `A \`useLocal\` cell the value lives in, two-way; not with \`value\` or \`defaultValue\`.`),
    prop('value', type, `The value, controlled: pair it with \`${event}\` to follow changes; not with \`bind\`.`),
    prop('defaultValue', type, 'Where it starts without `value` or `bind`; applies once, and a later change does nothing.'),
    changeEvent ? prop(event, `(value: ${type}, event: ${changeEvent}) => void`, `The last change of a composition reports \`composing: false\` even if the text stays the same.`)
      : prop(event, `(value: ${payload}) => void`, `Called with the new value on every change${pair ? `; \`[lower, upper]\` with \`${pair.values}\`` : ''}.`),
    ...(end ? [prop(end, `(value: ${payload}) => void`, 'Called once a change is finished: when the press lifts, or at once for a key or assistive step.')] : []),
    ...(pair ? [
      prop(pair.values, both, `Two values, \`[lower, upper]\`: two thumbs that cannot cross; needs \`${pair.labels}\`.`),
      prop(pair.labels, 'readonly [string, string]', `The accessible names of the two thumbs, with \`${pair.values}\` or a pair \`bind\`.`),
    ] : []),
  ];
}

export function viewCatalogue(schema, generated, families) {
  const authoring = declarations(AUTHORING, generated[`packages/lingxia-view/${AUTHORING}`]);
  const index = declarations(INDEX, readFileSync(join(packageRoot, INDEX), 'utf8').replace(/\r\n/g, '\n'));
  const version = JSON.parse(readFileSync(join(packageRoot, 'package.json'), 'utf8')).version;
  const contract = readFileSync(join(packageRoot, '../../contracts/view/api.d.ts'), 'utf8').replace(/\r\n/g, '\n');

  // Element props and style types have their own sections; types the contract declares stay.
  const declared = new Set([...contract.matchAll(/^export (?:declare )?(?:interface|type|class) (\w+)/gm)].map(m => m[1]));
  const byName = new Map(authoring.types.map(type => [type.name, type]));
  const inherited = (type, seen = new Set()) => type.heritage.flatMap(parent => {
    const base = byName.get(parent);
    if (!base || seen.has(parent)) return [];
    seen.add(parent);
    return [...base.fields, ...inherited(base, seen)];
  });
  const types = [...authoring.types, ...index.types]
    .filter(type => declared.has(type.name) || !/(Props|Style|Role)$/.test(type.name))
    .map(({ heritage, kind, fields, ...type }) => {
      const own = new Set(fields.map(field => field.name));
      return { ...type, kind, fields: [...fields, ...inherited({ heritage }).filter(field => !own.has(field.name))] };
    })
    .sort((a, b) => a.name.localeCompare(b.name));

  // Named types a member reaches: what its signatures name, then what those types name.
  const typeNames = new Map(types.map(type => [type.name, type]));
  const named = text => [...new Set((text.match(/\b[A-Z]\w*\b/g) ?? []).filter(name => typeNames.has(name)))];
  const reach = text => {
    const found = new Set(named(text));
    for (const name of [...found]) {
      const entry = typeNames.get(name);
      for (const next of named([entry.text ?? '', ...entry.fields.map(field => field.type)].join('\n'))) found.add(next);
    }
    return [...found].sort();
  };

  const members = [];
  for (const [name, signatures] of [...authoring.functions, ...index.functions]) {
    const every = signatures.length > 1 && signatures.every(signature => signature.doc);
    const description = [...new Set(signatures.map(signature => signature.doc).filter(Boolean))].join('\n\n');
    members.push({
      path: name,
      kind: name.includes('.') ? 'function' : memberKind(name),
      entry: '@lingxia/view',
      summary: summary(description),
      description,
      signatures: signatures.map(({ text, parameters, returns, doc }) => ({ text, parameters, returns, ...(every ? { doc } : {}) })),
      type: null,
      types: reach(signatures.map(signature => signature.text).join('\n')),
      tags: {},
      examples: signatures.flatMap(signature => signature.examples),
      source: signatures[0].source,
    });
  }
  for (const value of [...authoring.values, ...index.values]) {
    members.push({ path: value.name, kind: 'property', entry: '@lingxia/view', summary: summary(value.text), description: value.text,
      signatures: [], type: value.type, types: reach(value.type), tags: {}, examples: value.examples, source: value.source });
  }
  members.sort((a, b) => a.path.localeCompare(b.path));

  const elements = Object.entries(schema.elements).map(([name, element]) => {
    const { facts, binding, note } = elementFacts(schema, name);
    const own = Object.entries(element.props).filter(([prop]) => !element.component?.replaces.includes(prop));
    const props = [...bindingProps(element.binding).filter(prop => !element.props[prop.name]), ...[...Object.entries(element.component?.props ?? {}), ...own]
      .map(([prop, entry]) => ({ name: prop, type: entry.type, required: Boolean(entry.required), doc: entry.doc }))];
    return {
      name: shown(schema, name),
      kind: element.component ? 'component' : 'element',
      tag: element.wire,
      summary: facts[0],
      description: [...facts.slice(1), ...binding, ...(note ? [note] : [])].join('\n\n'),
      props,
      styles: element.style,
    };
  });

  // One entry per prop name; elements that give it the same type and doc share a variant.
  const common = (typeNames.get('Props')?.fields ?? []).filter(field => !['style', 'children'].includes(field.name));
  const props = new Map();
  const add = (name, type, required, doc, element) => {
    if (!props.has(name)) props.set(name, { name, kind: 'prop', variants: [] });
    const variants = props.get(name).variants;
    const same = variants.find(variant => variant.type === type && variant.doc === doc && variant.required === required);
    if (same) same.elements.push(element);
    else variants.push({ type, required, doc, elements: [element] });
  };
  for (const field of common) add(field.name, field.type.replace(/ \| undefined$/, ''), false, field.description, '*');
  for (const element of elements) for (const prop of element.props) add(prop.name, prop.type, prop.required, prop.doc, element.name);

  const keyFamilies = new Map();
  const utilities = [];
  for (const [name, family] of [...families].sort(([a], [b]) => a.localeCompare(b))) {
    if (family.supported.length) {
      utilities.push({ name, kind: 'utility', section: family.section, classes: family.supported.slice(0, family.supported.length > 12 ? 6 : 12), count: family.supported.length, keys: [...family.keys], ...(family.rejected.size ? { refused: refusals(family.rejected) } : {}) });
      for (const key of family.keys) keyFamilies.set(key, [...(keyFamilies.get(key) ?? []), name]);
    } else if (family.rejected.size) utilities.push({ name, kind: 'utility', classes: [], count: 0, keys: [], refused: refusals(family.rejected) });
  }

  const elementNames = Object.keys(schema.elements);
  const accepted = Object.fromEntries(elementNames.map(name => [name, elementStyle(schema, schema.elements[name])]));
  const styles = Object.entries(schema.style).filter(([, entry]) => !entry.internal).map(([key, entry]) => {
    const by = elementNames.filter(name => accepted[name].includes(key));
    return { name: key, kind: 'style', type: entry.type, css: [entry.css ?? []].flat(), doc: entry.doc, ...(entry.paint ? { paint: true } : {}),
      elements: by.length === elementNames.length ? ['*'] : by.map(name => shown(schema, name)), classes: (keyFamilies.get(key) ?? []).slice(0, 6) };
  });

  const errors = Object.entries(schema.errors).sort(([a], [b]) => a.localeCompare(b))
    .map(([code, entry]) => ({ name: code, kind: 'error', stages: entry.stages, severity: entry.severity, when: entry.when, fix: entry.fix }));

  return `${JSON.stringify({
    generated: 'Generated from contracts/view by contracts/view/generate.mjs; do not edit.',
    schema: SCHEMA,
    package: '@lingxia/view',
    version,
    members,
    types,
    elements,
    props: [...props.values()],
    errors,
    styles,
    utilities,
    reexports: index.reexports,
    exports: [...new Set([...authoring.exports, ...index.exports, ...Object.keys(index.reexports)])].sort(),
  }, null, 2)}\n`;
}

