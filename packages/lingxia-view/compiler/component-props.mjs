import { at, forEachChild, isFunctionLike, jsxAttrName, jsxTagNameText, propKeyName, unwrapExpression } from './source.mjs';
import { packageOf } from './packages.mjs';
import { wrongPropHint } from './suggest.mjs';

const isData = name => /^data-[a-z][a-z0-9-]*$/.test(name);
const fromView = file => packageOf(file.fileName)?.name === '@lingxia/view';
// A shape's names, each with the types it is declared with; `undefined` stands for one not read.
const merged = shapes => {
  if (!shapes.every(Boolean)) return undefined;
  const names = new Map();
  for (const shape of shapes) for (const [name, types] of shape.names) names.set(name, [...names.get(name) ?? [], ...types]);
  return { names, data: shapes.some(shape => shape.data) };
};
/** The type `value` is given with one of `by`; `any` and `const` name none. */
const givenType = (value, ...by) => {
  while (value?.type === 'ParenthesizedExpression') value = value.expression;
  const type = by.includes(value?.type) ? value.typeAnnotation : undefined;
  return type?.type === 'TSAnyKeyword' || type?.typeName?.name === 'const' ? undefined : type;
};
const shapeOf = (names = [], data = false) => ({ names: new Map(names.map(name => (Array.isArray(name) ? name : [name, [undefined]]))), data });

/** What `file` declares at its top level, by name: an interface may be written in parts, a function as overloads. */
const declarationsOf = file => {
  const declared = new Map();
  for (const statement of file.body) {
    const node = (statement.type === 'ExportNamedDeclaration' || statement.type === 'ExportDefaultDeclaration') && statement.declaration || statement;
    if (node.id?.name) declared.set(node.id.name, [...declared.get(node.id.name) ?? [], node]);
  }
  return declared;
};

/**
 * What a component takes, as far as it can be told for certain. A shape or a target that cannot be
 * read is `undefined`, and nothing is reported about it: a false alarm is worse than a miss.
 */
class Components {
  constructor(checker, acceptsProp) {
    this.checker = checker;
    this.acceptsProp = acceptsProp;
    this.known = new Map();
    /** Every file a verdict rests on; one that holds only types is in no bundle. */
    this.files = new Set();
    this.declared = new Map();
    /** By file: its identifiers by name, and the counts of the names asked for so far. */
    this.reads = new Map();
  }

  declarations(file, name, types) {
    if (!this.declared.has(file)) this.declared.set(file, declarationsOf(file));
    return (this.declared.get(file).get(name) ?? []).filter(node => types.includes(node.type));
  }

  /** The prop names type `node` declares. `scope` holds the type arguments in reach, by parameter name. */
  shape(node, file, scope = new Map(), seen = new Set()) {
    while (node?.type === 'TSParenthesizedType' || (node?.type === 'TSTypeOperator' && node.operator === 'readonly')) node = node.typeAnnotation;
    if (!node || seen.has(node)) return undefined;
    this.files.add(file.fileName);
    const inner = new Set(seen).add(node);
    const read = (part, from = file, bound = scope) => this.shape(part, from, bound, inner);
    switch (node.type) {
      case 'TSTypeLiteral': return this.members(node.members, file, scope);
      case 'TSInterfaceBody': return this.members(node.body, file, scope);
      case 'TSUnionType':
      case 'TSIntersectionType': return merged(node.types.map(part => read(part)));
      case 'TSMappedType': {
        // `{ [K in keyof Actions]?: never }`
        if (node.nameType) return undefined;
        return this.keys(node.constraint, file, scope, inner);
      }
      case 'TSTypeReference': break;
      default: return undefined;
    }
    if (node.typeName.type !== 'Identifier') return undefined;
    const name = node.typeName.name;
    const args = node.typeArguments?.params ?? [];
    if (scope.has(name)) {
      const bound = scope.get(name);
      return bound && this.shape(bound.node, bound.file, bound.scope, inner);
    }
    const symbol = this.checker.resolveTypeReference(node, file);
    if (!symbol?.node) {
      if (['Readonly', 'Partial', 'Required', 'NoInfer'].includes(name)) return read(args[0]);
      if (name !== 'Omit' && name !== 'Pick') return undefined;
      const keys = this.keys(args[1], file, scope, inner);
      if (!keys || name === 'Pick') return keys;
      const base = read(args[0]);
      return base && shapeOf([...base.names].filter(([key]) => !keys.names.has(key)), base.data);
    }
    if (name === 'ComponentProps' && args[0]?.type === 'TSTypeQuery' && fromView(symbol.file)) {
      return this.of(this.checker.resolveSymbol(args[0].exprName))?.shape;
    }
    const bound = this.bound(symbol, args, file, scope);
    if (symbol.node.type === 'TSTypeAliasDeclaration') return read(symbol.node.typeAnnotation, symbol.file, bound);
    if (symbol.node.type !== 'TSInterfaceDeclaration') return undefined;
    const parts = this.declarations(symbol.file, symbol.node.id.name, ['TSInterfaceDeclaration']);
    return merged((parts.length ? parts : [symbol.node]).flatMap(part => [
      read(part.body, symbol.file, bound),
      ...(part.extends ?? []).map(parent =>
        read({ type: 'TSTypeReference', typeName: parent.expression, typeArguments: parent.typeArguments }, symbol.file, bound)),
    ]));
  }

  /** The type arguments of a reference to `symbol`, by the names its declaration gives them. */
  bound(symbol, args, file, scope) {
    const bound = new Map();
    for (const [index, param] of (symbol.node.typeParameters?.params ?? []).entries()) {
      // A default may name the parameters before it: `<Base, Props = Base>`.
      const given = args[index] ? { node: args[index], file, scope } : param.default && { node: param.default, file: symbol.file, scope: new Map(bound) };
      bound.set(param.name.name ?? param.name, given);
    }
    return bound;
  }

  members(members, file, scope) {
    const names = [];
    let data = false;
    for (const member of members) {
      if (member.type === 'TSIndexSignature') {
        const key = member.parameters[0]?.typeAnnotation?.typeAnnotation;
        if (key?.type !== 'TSTemplateLiteralType' || key.quasis[0].value.raw !== 'data-') return undefined;
        data = true;
        continue;
      }
      const name = member.type === 'TSPropertySignature' || member.type === 'TSMethodSignature' ? propKeyName(member.key, member.computed) : undefined;
      if (name === undefined) return undefined;
      names.push([name, [{ node: member.typeAnnotation?.typeAnnotation, file, scope }]]);
    }
    return shapeOf(names, data);
  }

  /** What one entry of a list type declares: `readonly Item[]`, `Array<Item>`. */
  entry(type) {
    if (!type?.node) return undefined;
    const { file, scope } = type;
    let { node } = type;
    while (node.type === 'TSParenthesizedType' || (node.type === 'TSTypeOperator' && node.operator === 'readonly')) node = node.typeAnnotation;
    if (node.type === 'TSUnionType') {
      const lists = node.types.filter(part => part.type !== 'TSUndefinedKeyword' && part.type !== 'TSNullKeyword');
      return lists.length ? merged(lists.map(part => this.entry({ node: part, file, scope }))) : undefined;
    }
    if (node.type === 'TSArrayType') return this.shape(node.elementType, file, scope);
    const list = node.type === 'TSTypeReference' && ['Array', 'ReadonlyArray'].includes(node.typeName.name) && !this.checker.resolveTypeReference(node, file);
    return list ? this.shape(node.typeArguments?.params[0], file, scope) : undefined;
  }

  /** The names a type of keys stands for: literals, `keyof` a type read in full, an alias or a union of those. */
  keys(node, file, scope, seen) {
    while (node?.type === 'TSParenthesizedType') node = node.typeAnnotation;
    if (!node || seen.has(node)) return undefined;
    const inner = new Set(seen).add(node);
    if (node.type === 'TSUnionType') return merged(node.types.map(part => this.keys(part, file, scope, inner)));
    if (node.type === 'TSTypeOperator' && node.operator === 'keyof') {
      const shape = this.shape(node.typeAnnotation, file, scope, inner);
      return shape && shapeOf([...shape.names.keys()], shape.data);
    }
    if (node.type === 'TSTypeReference') {
      if (scope.has(node.typeName.name)) {
        const given = scope.get(node.typeName.name);
        return given && this.keys(given.node, given.file, given.scope, inner);
      }
      const symbol = this.checker.resolveTypeReference(node, file);
      if (symbol?.node?.type !== 'TSTypeAliasDeclaration') return undefined;
      this.files.add(symbol.file.fileName);
      return this.keys(symbol.node.typeAnnotation, symbol.file, this.bound(symbol, node.typeArguments?.params ?? [], file, scope), inner);
    }
    const type = this.checker.evaluateTypeNode(node, file);
    return type?.kind === 'literals' ? shapeOf(type.values) : undefined;
  }

  /** The component `symbol` names, or `undefined`: its declared props, whether those are all it takes, and its code. */
  of(symbol) {
    // `ListDetail.List = ListPane`
    if (symbol?.kind === 'member' && symbol.node.parent?.type === 'AssignmentExpression') {
      const { right } = symbol.node.parent;
      return givenType(right, 'TSAsExpression') ? undefined : this.of(this.checker.resolveSymbol(unwrapExpression(right)));
    }
    // `export default ({ title }: Props) => …`
    if (symbol?.kind === 'import') symbol = this.checker.unnamedDefault(symbol);
    if (!symbol?.node || (symbol.kind !== 'function' && !(symbol.kind === 'variable' && symbol.varKind === 'const'))) return undefined;
    if (this.known.has(symbol.node)) return this.known.get(symbol.node);
    this.known.set(symbol.node, undefined);
    const found = this.read(symbol);
    this.known.set(symbol.node, found);
    return found;
  }

  read(symbol) {
    this.files.add(symbol.file.fileName);
    // The View declares all its components take; so does a package that publishes a catalogue of
    // them, whose components also pass `data-*` on.
    const view = fromView(symbol.file);
    const complete = view || Boolean(packageOf(symbol.file.fileName)?.catalog);
    const component = (shape, functions) => shape && { shape, view, complete, file: symbol.file, functions: functions.filter(fn => fn.body) };
    let functions;
    if (symbol.kind === 'variable') {
      const type = symbol.typeAnnotation ?? givenType(symbol.initializer, 'TSAsExpression');
      const value = unwrapExpression(symbol.initializer);
      if (type) {
        const named = type.type === 'TSTypeReference' && type.typeName.name === 'Component' && this.checker.resolveTypeReference(type, symbol.file);
        const props = type.type === 'TSFunctionType' ? type.params[0]?.typeAnnotation?.typeAnnotation : named && fromView(named.file) ? type.typeArguments?.params[0] : undefined;
        const typed = component(this.shape(props, symbol.file), isFunctionLike(value) ? [value] : []);
        // `Base as Component<…>`: what `Base` takes arrives all the same.
        if (typed && value?.type === 'Identifier') typed.targets = { tags: [], parts: [this.of(this.checker.resolveSymbol(value))], names: new Set() };
        return typed;
      }
      if (value?.type === 'Identifier') return this.of(this.checker.resolveSymbol(value));
      if (!isFunctionLike(value)) return undefined;
      functions = [value];
    } else {
      const overloads = this.declarations(symbol.file, symbol.node.id?.name, ['FunctionDeclaration', 'TSDeclareFunction']);
      functions = overloads.includes(symbol.node) ? overloads : [symbol.node];
    }
    return component(merged(functions.map(fn => {
      if (!fn.params.length) return shapeOf();
      const param = fn.params[0].type === 'AssignmentPattern' ? fn.params[0].left : fn.params[0];
      const own = new Map((fn.typeParameters?.params ?? []).map(each => [each.name.name ?? each.name, undefined]));
      return this.shape(param.typeAnnotation?.typeAnnotation, symbol.file, own);
    })), functions);
  }

  /** Whether `component` may take a prop called `name`: it declares it, or hands on what it does not declare. */
  takes(component, name, seen = new Set()) {
    if (!component || seen.has(component)) return true;
    const { shape, view, complete, functions } = component;
    if (shape.names.has(name) || (shape.data && isData(name))) return true;
    if (complete) return isData(name) && !view;
    component.targets ??= functions.length ? this.targets(functions) : null;
    if (!component.targets) return true;
    const inner = new Set(seen).add(component);
    return component.targets.names.has(name) || component.targets.tags.some(tag => this.acceptsProp(tag, name)) ||
      component.targets.parts.some(part => this.takes(part, name, inner));
  }

  /**
   * The names a component's code takes out of its props, whatever their type was seen to hold, and
   * the tags and components that the props it does not name are spread on; `null` if they go
   * anywhere else.
   */
  targets(functions) {
    const tags = [], parts = [], names = new Set();
    const follow = (binding, scope) => {
      if (binding?.type === 'AssignmentPattern') binding = binding.left;
      if (binding?.type === 'ObjectPattern') {
        for (const entry of binding.properties) if (entry.type === 'Property') names.add(propKeyName(entry.key, entry.computed));
        if (names.has(undefined)) return false;
        binding = binding.properties.find(entry => entry.type === 'RestElement')?.argument;
      }
      if (binding?.type !== 'Identifier') return true;
      let followed = true;
      const visit = node => {
        if (!followed) return;
        if (node.type === 'Identifier' && node !== binding && node.name === binding.name && this.checker.getSymbolAtLocation(node)?.idNode === binding) {
          let use = node;
          while (use.parent.type.startsWith('TS') || use.parent.type === 'ParenthesizedExpression') use = use.parent;
          const by = use.parent;
          if (by.type === 'JSXSpreadAttribute') {
            const tag = by.parent.name;
            if (tag.type === 'JSXIdentifier' && /^[a-z]/.test(tag.name)) tags.push(tag.name);
            else parts.push(this.of(this.checker.resolveSymbol(tag)));
          } else if (by.type === 'VariableDeclarator' && by.init === use) followed = follow(by.id, scope);
          else if (by.type === 'MemberExpression' && by.object === use && !by.computed) names.add(by.property.name);
          else followed = false;
        }
        forEachChild(node, visit);
      };
      visit(scope);
      return followed;
    };
    return functions.every(fn => follow(fn.params[0], fn)) ? { tags, parts, names } : null;
  }

  /**
   * The names an object spread is seen to write: a literal's, or those of a const written for this
   * spread alone. `undefined` for anything else, and so for a literal that stands in for it
   * (`person ?? { … }`): it is written to that value's type.
   */
  written(expression, file) {
    if (givenType(expression, 'TSAsExpression', 'TSSatisfiesExpression')) return undefined;
    const node = unwrapExpression(expression);
    const either = (...sides) => {
      const names = sides.map(side => this.written(side, file));
      return names.every(Boolean) ? names.flat() : undefined;
    };
    switch (node?.type) {
      case 'ConditionalExpression': return either(node.consequent, node.alternate);
      case 'LogicalExpression': return node.operator === '&&' ? this.written(node.right, file) : either(node.left, node.right);
      case 'Identifier': {
        if (node.name === 'undefined') return [];
        const symbol = this.checker.resolveSymbol(node);
        return this.onlyUse(symbol, node, file) ? this.written(symbol.initializer, file) : undefined;
      }
      case 'Literal': return [];
      case 'ObjectExpression': return node.properties.flatMap(entry => entry.type === 'SpreadElement'
        ? this.written(entry.argument, file) ?? []
        : [propKeyName(entry.key, entry.computed)].filter(name => name !== undefined));
      default: return undefined;
    }
  }

  /** The keys written in the object literals of a const list written for `prop` alone. */
  listed(prop, file) {
    const use = prop.value?.type === 'JSXExpressionContainer' && prop.value.expression;
    const symbol = use?.type === 'Identifier' && this.checker.resolveSymbol(use);
    const list = symbol && unwrapExpression(symbol.initializer);
    if (list?.type !== 'ArrayExpression' || givenType(symbol.initializer, 'TSAsExpression', 'TSSatisfiesExpression') || !this.onlyUse(symbol, use, file)) return [];
    return list.elements.filter(entry => entry?.type === 'ObjectExpression').flatMap(entry => entry.properties)
      .filter(entry => entry.type === 'Property' && propKeyName(entry.key, entry.computed) !== undefined);
  }

  /**
   * Whether `symbol` is a const of `file` that only `use` reads and no type is written for. One
   * that is exported, or read twice, may hold a key for its other reader.
   */
  onlyUse(symbol, use, file) {
    if (symbol?.kind !== 'variable' || symbol.varKind !== 'const' || symbol.typeAnnotation || symbol.file !== file) return false;
    if (symbol.idNode.parent.parent.parent.type === 'ExportNamedDeclaration') return false;
    const { of, unknown } = this.readsOf(use.name, file);
    return (of.get(symbol.idNode) ?? 0) + unknown === 1;
  }

  /**
   * How often each binding called `name` is read in `file`, by its declaration, and how often the
   * name stands where no binding was found. The file is walked once and a name counted once: a
   * long file can hold hundreds of lists.
   */
  readsOf(name, file) {
    if (!this.reads.has(file)) {
      const identifiers = new Map();
      const visit = node => {
        if (node.type === 'Identifier' || node.type === 'JSXIdentifier') {
          if (!identifiers.has(node.name)) identifiers.set(node.name, []);
          identifiers.get(node.name).push(node);
        }
        forEachChild(node, visit);
      };
      visit(file);
      this.reads.set(file, { identifiers, counts: new Map() });
    }
    const { identifiers, counts } = this.reads.get(file);
    if (!counts.has(name)) {
      const of = new Map();
      let unknown = 0;
      for (const node of identifiers.get(name)) {
        const named = this.checker.getSymbolAtLocation(node);
        // A JSX name without a symbol is an attribute's.
        if (!named) unknown += node.type === 'Identifier' ? 1 : 0;
        else if (named.idNode !== node) of.set(named.idNode, (of.get(named.idNode) ?? 0) + 1);
      }
      counts.set(name, { of, unknown });
    }
    return counts.get(name);
  }
}

/**
 * Props written on a component that takes no such prop, as `file:line:col: VIEW_PROP: …`, and the
 * files the verdict rests on. TypeScript lets these through: it checks no hyphenated JSX name and
 * no extra key in a spread.
 */
export function componentPropProblems(files, checker, acceptsProp) {
  const components = new Components(checker, acceptsProp);
  const problems = [];
  for (const file of files) {
    const visit = node => {
      if (node.type === 'JSXOpeningElement' && !(node.name.type === 'JSXIdentifier' && /^[a-z]/.test(node.name.name))) {
        const component = components.of(checker.resolveSymbol(node.name));
        const check = (prop, name, how) => {
          if (name === 'key' || name === 'translate' || components.takes(component, name)) return;
          const tag = jsxTagNameText(node.name);
          const own = packageOf(component.file.fileName)?.dir === packageOf(file.fileName)?.dir;
          const hint = wrongPropHint(name, component.shape.names.keys())
            || (own ? `, which would drop it: declare it in ${tag}'s props and hand it to an element, or remove it` : '');
          problems.push(`${at(prop)}: VIEW_PROP: ${name} is not a property of <${tag}>${how}${hint}`);
        };
        if (component) for (const prop of node.attributes) {
          if (prop.type !== 'JSXAttribute') {
            for (const name of new Set(components.written(prop.argument, file))) check(prop, name, ' (spread)');
            continue;
          }
          const name = jsxAttrName(prop);
          check(prop, name, '');
          // The lxapp's own component may hand an entry's rest on.
          const keys = component.complete ? components.listed(prop, file) : [];
          const entry = keys.length && merged((component.shape.names.get(name) ?? [undefined]).map(type => components.entry(type)));
          if (entry) for (const key of keys) {
            const written = propKeyName(key.key, key.computed);
            if (entry.names.has(written) || (entry.data && isData(written))) continue;
            problems.push(`${at(key)}: VIEW_PROP: ${written} is not a property of an entry of ${name} on <${jsxTagNameText(node.name)}>${wrongPropHint(written, entry.names.keys())}`);
          }
        }
      }
      forEachChild(node, visit);
    };
    visit(file);
  }
  return { problems, files: [...components.files] };
}
