// Shared View contract schema loader, path roots, and authoring-rule helpers.
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

export const contractsRoot = fileURLToPath(new URL('.', import.meta.url));
export const repositoryRoot = join(contractsRoot, '../..');
export const packageRoot = join(repositoryRoot, 'packages/lingxia-view');
// esbuild, TypeScript and Tailwind are @lingxia/view's dependencies: resolve them from there.
export const { resolveDependency, loadDependency } = await import(pathToFileURL(join(packageRoot, 'compiler/dependencies.mjs')).href);

export async function readSchema() {
  return JSON.parse(await readFile(join(contractsRoot, 'schema.json'), 'utf8'));
}

/** Style properties an element accepts, from its style groups. */
export function elementStyle(schema, element) {
  const groups = new Map(Object.entries(schema.styleGroups));
  for (const [name, entry] of Object.entries(schema.style)) {
    if (!groups.has(entry.group)) groups.set(entry.group, []);
    if (!groups.get(entry.group).includes(name)) groups.get(entry.group).push(name);
  }
  return [...new Set(element.style.flatMap(group => {
    if (!groups.has(group)) throw Error(`schema.json: unknown style group ${group}`);
    return groups.get(group);
  }))];
}

// "an <input> or a <button>".
const tagList = tags => tags.map(tag => `${/^[aeiou]/.test(tag) ? 'an' : 'a'} <${tag}>`).join(' or ');

/** schema.json `rules` with every default message filled in: what the runtime, the compiler and the docs read. */
export function rules(schema, common) {
  const { role = {}, elementRole = {}, prop = {}, run = {}, trait = {}, exclusive = {}, key = {} } = schema.rules ?? {};
  const kinds = new Set(Object.keys(schema.elements));
  const known = (where, tags) => { for (const tag of tags ?? []) if (!kinds.has(tag)) throw Error(`schema.json: rules.${where} names unknown element ${tag}`); };
  const roles = new Set(schema.options.role);
  const out = { role: {}, elementRole: {}, prop: {}, run: {}, trait: {}, exclusive: {}, key };
  const rolesKnown = (where, list) => { for (const name of list ?? []) if (!roles.has(name)) throw Error(`schema.json: rules.${where} names unknown role ${name}`); };
  for (const [name, list] of Object.entries(role)) {
    if (!roles.has(name)) throw Error(`schema.json: rules.role names unknown role ${name}`);
    out.role[name] = list.map(rule => {
      known(`role.${name}`, rule.tags);
      return { ...rule, error: rule.error ?? `role="${name}" belongs on ${tagList(rule.tags)}` };
    });
  }
  for (const [tag, rule] of Object.entries(elementRole)) {
    known('elementRole', [tag]);
    rolesKnown(`elementRole.${tag}`, [...rule.roles, ...(rule.implied ? [rule.implied] : [])]);
    out.elementRole[tag] = rule;
  }
  const props = new Set([...(common ?? []), ...Object.values(schema.elements).flatMap(element => Object.keys(element.props))]);
  // A trait's props need its key, and a form of the key may refuse some: the same rules as any prop's.
  for (const [name, entry] of Object.entries(trait)) {
    known(`trait.${name}`, entry.on);
    // The key is on every element of the trait; a member an element lacks is simply not there.
    for (const tag of entry.on) if (!schema.elements[tag].props[entry.key]) throw Error(`schema.json: rules.trait.${name}: <${tag}> has no prop ${entry.key}`);
    for (const member of entry.props) if (!entry.on.some(tag => schema.elements[tag].props[member])) throw Error(`schema.json: rules.trait.${name}: no element has ${member}`);
    // `requires`: members the key needs; `refuses`: other props of the element the key turns away.
    for (const member of entry.requires ?? []) if (!entry.props.includes(member)) throw Error(`schema.json: rules.trait.${name}: requires ${member}, which is not one of its props`);
    for (const other of entry.refuses ?? []) if (!entry.on.every(tag => schema.elements[tag].props[other])) throw Error(`schema.json: rules.trait.${name}: refuses ${other}, which an element lacks`);
    // `types`: an element prop the key's forms take at another type (`<canvas context="webgpu" ref>`).
    for (const other of Object.keys(entry.types ?? {})) if (!entry.on.every(tag => schema.elements[tag].props[other]) || entry.props.includes(other) || entry.refuses?.includes(other))
      throw Error(`schema.json: rules.trait.${name}: types ${other}, which an element lacks or the trait already lists`);
    if (entry.requires?.length && !entry.missing) throw Error(`schema.json: rules.trait.${name}: requires needs a missing message`);
    if (entry.refuses?.length && !entry.refused) throw Error(`schema.json: rules.trait.${name}: refuses needs a refused message`);
    out.trait[name] = entry;
    for (const member of entry.props) {
      const derived = [{ on: entry.on, with: [entry.key], error: entry.error.replaceAll('{prop}', member) }];
      for (const form of entry.forms ?? []) if (form.without?.[member])
        derived.push({ on: entry.on, not: { [entry.key]: form.values }, error: form.without[member] });
      (out.prop[member] ??= []).push(...derived);
    }
    if (entry.requires?.length) (out.prop[entry.key] ??= []).push({ on: entry.on, with: entry.requires, error: entry.missing });
    for (const other of entry.refuses ?? [])
      (out.prop[other] ??= []).push({ on: entry.on, without: [entry.key], error: entry.refused.replace('{prop}', other) });
  }
  // At most one of an exclusive group, and a companion only with its own member.
  for (const [name, entry] of Object.entries(exclusive)) {
    known(`exclusive.${name}`, entry.on);
    for (const member of [...entry.props, ...Object.values(entry.with ?? {}).flat(), ...(entry.orElse ? [entry.orElse] : [])])
      for (const tag of entry.on) if (!schema.elements[tag].props[member]) throw Error(`schema.json: rules.exclusive.${name}: <${tag}> has no prop ${member}`);
    out.exclusive[name] = entry;
    for (const member of entry.props) {
      const others = entry.props.filter(other => other !== member);
      (out.prop[member] ??= []).push({ on: entry.on, without: others, error: entry.error.replace('{prop}', member).replace('{other}', others.join(' or ')) });
      for (const companion of entry.with?.[member] ?? [])
        (out.prop[companion] ??= []).push({ on: entry.on, with: [member], error: entry.companion.replace('{prop}', companion) });
      if (entry.with?.[member]) (out.prop[member] ??= []).push({ on: entry.on, with: entry.with[member], error: entry.needs.replace('{prop}', member) });
    }
  }
  for (const [name, list] of Object.entries(prop)) {
    if (common && !props.has(name)) throw Error(`schema.json: rules.prop names unknown prop ${name}`);
    (out.prop[name] ??= []).push(...list.map(rule => {
      for (const part of [rule, ...(rule.any ?? [])]) {
        known(`prop.${name}`, [...(part.tags ?? []), ...(part.on ?? [])]);
        rolesKnown(`prop.${name}`, part.role);
      }
      if (!rule.error) throw Error(`schema.json: rules.prop.${name} needs an error that names the fix`);
      return rule;
    }));
  }
  for (const [tag, list] of Object.entries(run)) {
    if (schema.elements[tag]?.children !== 'runs') throw Error(`schema.json: rules.run.${tag} is not a run element`);
    if (common) for (const name of list) if (!common.includes(name)) throw Error(`schema.json: rules.run.${tag} names ${name}, which not every element takes`);
    out.run[tag] = list;
  }
  return out;
}

/** The schema with each element and component prop's `doc` resolved from `propDocs`; every prop and style key needs one. */
export function documented(schema) {
  const missing = [];
  const elements = Object.fromEntries(Object.entries(schema.elements).map(([tag, element]) => {
    const resolve = props => Object.fromEntries(Object.entries(props).map(([prop, entry]) => {
      const doc = entry.doc ?? schema.propDocs[prop];
      if (!doc) missing.push(`<${tag}> ${prop}`);
      return [prop, { ...entry, doc }];
    }));
    return [tag, { ...element, props: resolve(element.props), ...(element.component ? { component: { ...element.component, props: resolve(element.component.props) } } : {}) }];
  }));
  for (const [key, entry] of Object.entries(schema.style)) if (!entry.internal && !entry.doc) missing.push(`style ${key}`);
  if (missing.length) throw Error(`schema.json: needs a doc: ${missing.join(', ')}`);
  return { ...schema, elements };
}

/**
 * The schema the generated reference describes. `preview` has two shapes: `true` on a prop,
 * trait or error leaves the whole entry out until it ships; an object on a published error
 * holds back only the stages, `when` and `fix` it carries, which `raisedError` merges for sources.
 */
export function published(schema) {
  const keep = entries => Object.fromEntries(Object.entries(entries).filter(([, entry]) => entry.preview !== true));
  const elements = Object.fromEntries(Object.entries(schema.elements).map(([tag, element]) => [tag, { ...element, props: keep(element.props) }]));
  const errors = Object.fromEntries(Object.entries(keep(schema.errors)).map(([key, { preview, ...entry }]) => [key, entry]));
  return { ...schema, elements, errors, rules: { ...schema.rules, trait: keep(schema.rules?.trait ?? {}) } };
}

/** The roles a page may name: not one the engine resolves from another, nor one only a host's theme sets. */
export const pageRoles = schema => schema.roles.filter(role => !role.internal && role.scope !== 'host');

/** The roles an app's own color is proven on: page grounds and soft fills. A translucent one proves nothing without what lies under it. */
export const groundRoles = schema => pageRoles(schema).filter(({ name }) =>
  /^(media-)?canvas$|^surface(-|$)/.test(name) || (/-soft$/.test(name) && !/^on-|^neutral-/.test(name)));

/** An error as its sources raise it: a published error's preview stages included. */
export const raisedError = entry => entry.preview && entry.preview !== true
  ? { ...entry, stages: [...new Set([...entry.stages, ...(entry.preview.stages ?? [])])] } : entry;

/**
 * Whether a trait's rule can be a type union. A union keyed on a handler cannot survive
 * `Omit<…Props, K>` and a spread (TypeScript tells union members apart only by literal keys), so
 * a wrapper forwarding the props would fail; that rule is left to the build.
 */
export const typedTrait = (element, entry) => !/=>/.test(element.props[entry.key].type);
