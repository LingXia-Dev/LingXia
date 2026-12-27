// Every artifact derived from schema.json. `--check` fails on drift instead of writing.
import { readFile, writeFile, mkdir } from 'node:fs/promises';
import { readFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import {
  contractsRoot,
  repositoryRoot,
  packageRoot,
  resolveDependency,
  loadDependency,
  readSchema,
  groundRoles,
  pageRoles,
  elementStyle,
  rules,
  documented,
  typedTrait,
} from './schema.mjs';
import { docs } from './docs.mjs';
import { webgpuStream } from './webgpu.mjs';
import { namedColors, systemColors } from '../../packages/lingxia-view/src/style/css-color.js';
import { genericFamilies } from '../../packages/lingxia-view/src/style/font.js';

// System colors as CSS writes them (`CanvasText`); the parser takes any case.
const SYSTEM_WORDS = ['Selected', 'Highlight', 'Visited', 'Accent', 'Button', 'Canvas', 'Active', 'Border', 'Color', 'Field', 'Gray', 'Item', 'Link', 'Mark', 'Text', 'Face'];
const casedSystemColor = name => name.replace(new RegExp(SYSTEM_WORDS.join('|'), 'gi'), word => SYSTEM_WORDS.find(known => known.toLowerCase() === word.toLowerCase()));
export {
  contractsRoot,
  repositoryRoot,
  packageRoot,
  resolveDependency,
  loadDependency,
  readSchema,
  elementStyle,
  rules,
  documented,
  typedTrait,
};
// Java accessors may not reuse a keyword or an Object method (`wait()`), so those take a suffix.
const javaMethod = name => name === 'class' ? 'klass' : ['wait', 'notify', 'notifyAll', 'getClass', 'hashCode', 'toString', 'equals', 'clone', 'finalize'].includes(name) ? `${name}Value` : name;

const { build } = await loadDependency('esbuild');
const ts = (await loadDependency('typescript')).default;

const header = '// Generated from contracts/view/schema.json; do not edit.\n';
const screaming = name => name.replace(/-/g, '_').replace(/([a-z0-9])([A-Z])/g, '$1_$2').toUpperCase();
const object = entries => JSON.stringify(Object.fromEntries(entries));

const childKinds = ['none', 'text', 'content', 'any', 'rows', 'runs'];

function validate(schema) {
  validateRoles(schema.roles ?? []);
  const ids = schema.fields.map(field => field.id);
  if (ids.some((id, index) => id !== index)) throw Error('schema.json: field ids must be dense and ordered');
  const keys = new Set();
  for (const field of schema.fields) {
    if (keys.has(field.key)) throw Error(`schema.json: duplicate field key ${field.key}`);
    keys.add(field.key);
    for (const tag of [field.tags ?? [], field.parent ?? []].flat())
      if (!schema.tags.includes(tag)) throw Error(`schema.json: field ${field.key} names unknown tag ${tag}`);
  }
  validateScales(schema);
  for (const [name, value] of Object.entries(schema.limits ?? {}))
    if (!Number.isSafeInteger(value) || value <= 0) throw Error(`schema.json: limit ${name} must be a positive integer`);
  for (const [key, entry] of Object.entries(schema.environment ?? {}))
    if (!['none', 'external', ...Object.keys(environmentChecks)].includes(entry.check) || !['device', 'push', 'session'].includes(entry.origin) || typeof entry.type !== 'string')
      throw Error(`schema.json: environment ${key} needs a type, a known check and an origin`);
  const stateIds = (schema.states ?? []).map(state => state.id);
  if (stateIds.some((id, index) => id !== index)) throw Error('schema.json: state ids must be dense and ordered');
  const stateKeys = new Set();
  for (const state of schema.states ?? []) {
    if (stateKeys.has(state.key)) throw Error(`schema.json: duplicate state key ${state.key}`);
    stateKeys.add(state.key);
    for (const tag of state.tags ?? []) {
      if (!schema.tags.includes(tag)) throw Error(`schema.json: state ${state.key} names unknown tag ${tag}`);
    }
  }
  const admitted = Object.keys(schema.admission ?? {});
  if (admitted.join() !== schema.tags.join()) throw Error('schema.json: admission must list every tag in tag order');
  for (const [tag, entry] of Object.entries(schema.admission)) {
    if (!childKinds.includes(entry.children)) throw Error(`schema.json: tag ${tag} has unknown children ${entry.children}`);
    for (const parent of [].concat(entry.parent ?? []))
      if (!schema.tags.includes(parent)) throw Error(`schema.json: tag ${tag} names unknown parent ${parent}`);
    for (const field of entry.requires ?? [])
      if (!keys.has(field)) throw Error(`schema.json: tag ${tag} requires unknown field ${field}`);
  }
  validateFrame(schema);
}

const FRAME_PRIMITIVES = new Set(['string', 'bool', 'u8', 'u32', 'u64', 'usize', 'i64', 'f32', 'f64', 'any']);

function validateFrame(schema) {
  const { semantics, input, frame, options = {} } = schema;
  if (!semantics || typeof semantics !== 'object') throw Error('schema.json: semantics section is required');
  for (const listKey of ['roles', 'liveRegions', 'events', 'actions']) {
    const list = semantics[listKey];
    if (!Array.isArray(list) || !list.length || list.some(v => typeof v !== 'string' || !v) || new Set(list).size !== list.length)
      throw Error(`schema.json: semantics.${listKey} must be a non-empty list of unique strings`);
  }
  if (!semantics.keys || typeof semantics.keys !== 'object' || !Object.keys(semantics.keys).length || Object.values(semantics.keys).some(v => typeof v !== 'string' || !v))
    throw Error('schema.json: semantics.keys must be a non-empty string map');
  if (!input || typeof input !== 'object') throw Error('schema.json: input section is required');
  const autoTokens = new Set(options['auto-complete'] ?? []);
  if (!input.autofill || typeof input.autofill !== 'object' || !Object.keys(input.autofill).length)
    throw Error('schema.json: input.autofill must be a non-empty string map');
  for (const [token, hint] of Object.entries(input.autofill)) {
    if (!autoTokens.has(token) || typeof hint !== 'string' || !hint)
      throw Error(`schema.json: input.autofill.${token} must map a known auto-complete token to a non-empty hint`);
  }
  if (!input.keys || typeof input.keys !== 'object' || !Object.keys(input.keys).length || Object.values(input.keys).some(v => typeof v !== 'string' || !v))
    throw Error('schema.json: input.keys must be a non-empty string map');

  if (!frame || typeof frame !== 'object' || !frame.types || typeof frame.types !== 'object' || !Object.keys(frame.types).length)
    throw Error('schema.json: frame.types must be a non-empty object');
  const { types, messages = {}, requests = [], encodes = [], fieldDocs = {} } = frame;
  const checkTypeRef = (where, ty) => {
    if (typeof ty !== 'string' || !ty) throw Error(`schema.json: invalid frame type at ${where}`);
    const parsed = frameType(ty);
    if (!parsed.base || /[\[\]?]/.test(parsed.base) || parsed.dims.some(d => d !== null && (!Number.isInteger(d) || d <= 0)))
      throw Error(`schema.json: invalid frame type ${ty} at ${where}`);
    if (!FRAME_PRIMITIVES.has(parsed.base) && !Object.hasOwn(types, parsed.base))
      throw Error(`schema.json: unknown frame type ${parsed.base} at ${where}`);
  };
  const typeFields = new Map();
  for (const [name, def] of Object.entries(types)) {
    if (!def || typeof def !== 'object' || Array.isArray(def)) throw Error(`schema.json: frame.types.${name} must be an object`);
    if (def.enum !== undefined) {
      if (!Array.isArray(def.enum) || !def.enum.length || def.enum.some(v => typeof v !== 'string' || !v) || new Set(def.enum).size !== def.enum.length || Object.keys(def).length !== 1)
        throw Error(`schema.json: frame.types.${name} enum must be a non-empty list of unique strings`);
      continue;
    }
    if (def.tagged !== undefined) {
      if (typeof def.tagged !== 'string' || !def.tagged || !def.variants || typeof def.variants !== 'object' || !Object.keys(def.variants).length)
        throw Error(`schema.json: frame.types.${name} tagged union needs a tag name and variants`);
      const shared = new Map([[def.tagged, 'string']]);
      for (const [vName, fields] of Object.entries(def.variants)) {
        if (!fields || typeof fields !== 'object' || Array.isArray(fields))
          throw Error(`schema.json: frame.types.${name}.variants.${vName} must be an object`);
        if (Object.hasOwn(fields, def.tagged))
          throw Error(`schema.json: frame.types.${name}.variants.${vName} redefines tag ${def.tagged}`);
        for (const [fieldKey, ty] of Object.entries(fields)) {
          checkTypeRef(`frame.types.${name}.variants.${vName}.${fieldKey}`, ty);
          const bare = ty.endsWith('?') ? ty.slice(0, -1) : ty;
          if (shared.has(fieldKey) && shared.get(fieldKey) !== bare)
            throw Error(`schema.json: frame.types.${name} field ${fieldKey} has conflicting types across variants (${shared.get(fieldKey)} vs ${bare})`);
          shared.set(fieldKey, bare);
        }
      }
      typeFields.set(name, new Set(shared.keys()));
      continue;
    }
    const entries = Object.entries(def);
    if (!entries.length) throw Error(`schema.json: frame.types.${name} must declare at least one field`);
    for (const [fieldKey, ty] of entries) checkTypeRef(`frame.types.${name}.${fieldKey}`, ty);
    typeFields.set(name, new Set(Object.keys(def)));
  }
  for (const [msg, target] of Object.entries(messages)) {
    if (!Object.hasOwn(types, target) || types[target].enum)
      throw Error(`schema.json: frame.messages.${msg} references unknown or non-record type ${target}`);
  }
  for (const req of requests) {
    if (!Object.hasOwn(types, req) || !types[req].tagged)
      throw Error(`schema.json: frame.requests entry ${req} must name a tagged frame type`);
  }
  for (const enc of encodes) {
    if (!Object.hasOwn(types, enc) || types[enc].enum)
      throw Error(`schema.json: frame.encodes entry ${enc} must name a struct frame type`);
  }
  for (const [docKey, note] of Object.entries(fieldDocs)) {
    const [owner, fieldKey, extra] = docKey.split('.');
    if (!owner || !fieldKey || extra || !typeFields.get(owner)?.has(fieldKey) || typeof note !== 'string' || !note)
      throw Error(`schema.json: frame.fieldDocs.${docKey} must target a known Type.field`);
  }
}

const environmentChecks = {
  enum: (key, entry) => `matches!(value[${JSON.stringify(key)}].as_str(), ${entry.values.map(v => `Some(${JSON.stringify(v)})`).join(' | ')})`,
  bool: key => `value[${JSON.stringify(key)}].is_boolean()`,
  range: (key, entry) => `value[${JSON.stringify(key)}].as_f64().is_some_and(|n| n.is_finite() && (${entry.range[0]}.0..=${entry.range[1]}.0).contains(&n))`,
  name: key => `value[${JSON.stringify(key)}].as_str().is_some_and(|s| !s.is_empty() && s.len() <= 128)`,
  edges: key => `["top", "right", "bottom", "left"].iter().all(|edge| value[${JSON.stringify(key)}][edge].as_f64().is_some_and(|n| n.is_finite() && (0.0..=16384.0).contains(&n)))`,
  capsule: key => `(value[${JSON.stringify(key)}].is_null() || (["x", "y", "width", "height"].iter().all(|side| value[${JSON.stringify(key)}][side].as_f64().is_some_and(|n| n.is_finite() && (-16384.0..=16384.0).contains(&n))) && ["width", "height"].iter().all(|side| value[${JSON.stringify(key)}][side].as_f64().is_some_and(|n| n >= 0.0))))`,
  keyboard: key => `value[${JSON.stringify(key)}]["height"].as_f64().is_some_and(|n| n.is_finite() && (0.0..=16384.0).contains(&n))`,
  hinge: key => `(value[${JSON.stringify(key)}].is_null() || (value[${JSON.stringify(key)}].is_object() && ["x", "y", "width", "height"].iter().all(|k| value[${JSON.stringify(key)}][k].as_f64().is_some_and(|n| n.is_finite() && (0.0..=16384.0).contains(&n))) && matches!(value[${JSON.stringify(key)}]["orientation"].as_str(), Some("vertical" | "horizontal")) && matches!(value[${JSON.stringify(key)}]["posture"].as_str(), Some("flat" | "half-opened"))))`,
  renderer: key => `(matches!(value[${JSON.stringify(key)}]["fallback"].as_str(), None | Some("driver")) && value[${JSON.stringify(key)}].as_object().is_some_and(|r| r.len() == 1))`,
};

// The Rust type each check carries; an entry's `rust` names another (e.g. an integer range).
const environmentTypes = {
  bool: 'bool', range: 'f64', name: 'String', edges: 'Edges', keyboard: 'Keyboard',
  capsule: 'Capsule', hinge: 'Hinge', renderer: 'Renderer', external: 'serde_json::Value',
};
const snake = key => key.replace(/([a-z0-9])([A-Z])/g, '$1_$2').toLowerCase();
const variant = value => value.split(/[-_]/).map(part => part[0].toUpperCase() + part.slice(1)).join('');

function environmentEnum(name, values, fallback) {
  const variants = values.map(value => `    #[serde(rename = ${JSON.stringify(value)})]\n    ${fallback === value ? '#[default]\n    ' : ''}${variant(value)},`).join('\n');
  return `#[derive(Clone, Copy, Debug, ${fallback === undefined ? '' : 'Default, '}PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ${name} {
${variants}
}

impl ${name} {
    pub fn as_str(self) -> &'static str {
        match self {
${values.map(value => `            Self::${variant(value)} => ${JSON.stringify(value)},`).join('\n')}
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
${values.map(value => `            ${JSON.stringify(value)} => Some(Self::${variant(value)}),`).join('\n')}
            _ => None,
        }
    }
}`;
}

/** The typed native snapshot: device facts plus pushes, without the keys the session adds. */
function environmentStruct(schema) {
  const native = Object.entries(schema.environment).filter(([, entry]) => entry.origin !== 'session');
  const enums = [];
  const fields = native.map(([key, entry]) => {
    let ty = entry.rust ?? environmentTypes[entry.check];
    if (entry.check === 'enum') {
      ty = variant(key);
      enums.push(environmentEnum(ty, entry.values, entry.default));
    }
    if (!ty) throw Error(`schema.json: environment ${key} has no Rust type`);
    const nullable = / \| null$/.test(entry.type);
    const attrs = [];
    if (nullable || entry.optional) ty = `Option<${ty}>`;
    if (entry.optional || entry.default !== undefined) attrs.push(entry.optional && !nullable ? 'default, skip_serializing_if = "Option::is_none"' : 'default');
    const doc = entry.doc ? `    /// ${entry.doc}\n` : '';
    return `${doc}${attrs.length ? `    #[serde(${attrs.join(', ')})]\n` : ''}    pub ${snake(key)}: ${ty},`;
  });
  return `/// The native environment snapshot (device facts plus host pushes) as \`view.env\` carries it.
pub mod env {
    use serde::{Deserialize, Serialize};

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct Environment {
${fields.map(field => field.replace(/^/gm, '    ')).join('\n')}
    }

    /// Top, right, bottom and left, in px.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
    pub struct Edges {
        pub top: f64,
        pub right: f64,
        pub bottom: f64,
        pub left: f64,
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
    pub struct Keyboard {
        pub height: f64,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
    pub struct Capsule {
        pub x: f64,
        pub y: f64,
        pub width: f64,
        pub height: f64,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
    pub struct Hinge {
        pub x: f64,
        pub y: f64,
        pub width: f64,
        pub height: f64,
        pub orientation: HingeOrientation,
        pub posture: HingePosture,
    }

${[...enums, environmentEnum('HingeOrientation', ['vertical', 'horizontal']), environmentEnum('HingePosture', ['flat', 'half-opened']), environmentEnum('RendererFallback', ['driver'])].join('\n\n').replace(/^(?=.)/gm, '    ')}

    #[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
    pub struct Renderer {
        pub fallback: Option<RendererFallback>,
    }

    impl Environment {
        /// The snapshot as the session's \`check_environment\` and the View read it.
        pub fn to_json(&self) -> serde_json::Value {
            serde_json::to_value(self).unwrap_or_default()
        }
    }
}`;
}

/** The native environment snapshot check, from the schema's \`environment\` section. */
function environmentRust(schema) {
  const checks = Object.entries(schema.environment).filter(([, entry]) => environmentChecks[entry.check]).map(([key, entry]) => {
    const check = environmentChecks[entry.check](key, entry);
    return entry.optional ? `(value.get(${JSON.stringify(key)}).is_none() || ${check})` : check;
  });
  const keys = Object.entries(schema.environment).map(([key, entry]) => `    (${JSON.stringify(key)}, ${JSON.stringify(entry.origin)}),`).join('\n');
  return `/// Environment keys and where each comes from: \`device\` facts, a host \`push\`, or the \`session\`.
pub const ENVIRONMENT_KEYS: &[(&str, &str)] = &[
${keys}
];

/// Whether a native environment snapshot (device facts plus pushes) is well formed.
pub fn check_environment(value: &serde_json::Value) -> bool {
    value.is_object()
        && ${checks.join('\n        && ')}
}`;
}

const roleVariant = name => name.split('-').map(part => part[0].toUpperCase() + part.slice(1)).join('');

function validateScales({ scales, scaledFields, fields }) {
  const names = scales.map(slot => slot.name);
  if (new Set(names).size !== names.length) throw Error('schema.json: scale slot names must be unique');
  const keys = new Set(fields.map(field => field.key));
  for (const slot of scales) {
    if (!/^[a-z]+(?:\.[A-Za-z0-9]+)?$/.test(slot.name) || typeof slot.doc !== 'string') throw Error(`schema.json: scale ${slot.name} needs a dotted name and a doc`);
    if (!scaledFields[slot.family]) throw Error(`schema.json: scale ${slot.name} has a family no field takes`);
  }
  for (const [family, members] of Object.entries(scaledFields))
    for (const key of members) if (!keys.has(key)) throw Error(`schema.json: scaledFields.${family} names unknown field ${key}`);
}

// The built-in pack's value per slot; `em` has none, it is the element's own font size.
function scaleDefaults({ scales }) {
  const pack = JSON.parse(readFileSync(join(repositoryRoot, 'crates/lingxia-theme/packs/default.json'), 'utf8'));
  return scales.map(({ pack: path }) => {
    if (!path) return null;
    const value = path.split('.').reduce((at, part) => at?.[part], pack);
    if (value === undefined) throw Error(`schema.json: scale pack path ${path} is not in the default pack`);
    const bezier = typeof value === 'string' && value.match(/^cubic-bezier\(([^)]*)\)$/);
    return bezier ? bezier[1].split(',').map(Number) : value;
  });
}

function validateRoles(roles) {
  const names = roles.map(role => role.name);
  if (!names.length || new Set(names).size !== names.length) throw Error('schema.json: role names must be unique');
  for (const role of roles) {
    if (!/^[a-z]+(?:-[a-z0-9]+)*$/.test(role.name) || typeof role.doc !== 'string') throw Error(`schema.json: role ${role.name} needs a kebab-case name and a doc`);
    if (!['authored', 'fixed', 'derived'].includes(role.tier)) throw Error(`schema.json: role ${role.name} needs a tier: authored, fixed or derived`);
    if (role.internal !== undefined && (role.internal !== true || role.tier !== 'derived' || !(surfaceLine(role, names) || textOf(role, names))))
      throw Error(`schema.json: internal role ${role.name} must be derived and named <role>-on-<surface>, for a role drawn inside surface-<surface>, or <role>-text, for one read as text`);
    if (role.scope !== undefined && (role.scope !== 'host' || role.internal)) throw Error(`schema.json: role ${role.name} takes scope "host" or none, and an internal role takes none`);
    for (const [background, ratio] of Object.entries(role.on ?? {})) {
      const ground = ground_(background);
      if (!ground || ![ground.role, ground.under ?? ground.role].every(name => names.includes(name)) || !(ratio >= 1 && ratio <= 21))
        throw Error(`schema.json: role ${role.name} needs a known background (a role, or \`<role>/<NN> over <role>\`) and a 1-21 contrast`);
    }
  }
}

/** An internal `<base>-on-<name>` role: `base` as drawn inside `surface-<name>`. */
function surfaceLine(role, names) {
  const found = role.name.match(/^(.+)-on-([a-z]+)$/);
  return found && names.includes(found[1]) && names.includes(`surface-${found[2]}`) && { base: found[1], surface: `surface-${found[2]}` };
}

/** The role an internal `<base>-text` role stands for where it colors text. */
function textOf(role, names) {
  const base = role.name.match(/^(.+)-text$/)?.[1];
  return names.includes(base) && base;
}

/**
 * Each surface that hands its contents other roles: surface → { role → the role it draws as }. On an overlay the
 * page's surfaces are the overlay: in dark they are darker, and would be holes in it.
 */
function surfaceRoles(schema) {
  const names = schema.roles.map(role => role.name);
  const scoped = { 'surface-overlay': { surface: 'surface-overlay', 'surface-raised': 'surface-overlay' } };
  for (const role of schema.roles.filter(role => role.internal && surfaceLine(role, names))) {
    const { base, surface } = surfaceLine(role, names);
    (scoped[surface] ??= {})[base] = role.name;
  }
  return scoped;
}

/** An `on` key: a role, or a role at an alpha laid over another (`accent/80 over surface`). */
function ground_(key) {
  const found = key.match(/^([a-z][a-z0-9-]*)(?:\/(\d{1,2}) over ([a-z][a-z0-9-]*))?$/);
  return found && { role: found[1], percent: found[2] && Number(found[2]), under: found[3] };
}

/** JSON Schema for a theme file, so editors complete role names and flag bad colors. */
function themeSchema(schema) {
  // Hover and pressed shades come from their solid fill, an internal role from the one it stands for; a theme writes neither.
  const roles = schema.roles.filter(role => !role.internal && !/-solid-(hover|pressed)$/.test(role.name));
  const color = { type: 'string', minLength: 1 };
  const look = {
    type: 'object',
    additionalProperties: false,
    properties: Object.fromEntries(roles.map(role => [role.name, { ...color, description: role.doc }])),
  };
  const steps = family => {
    const keys = schema.scales.filter(scale => scale.family === family).map(scale => scale.pack.split('.').pop());
    return { type: 'object', additionalProperties: false, properties: Object.fromEntries(keys.map(key => [key, { type: 'number', minimum: 0 }])) };
  };
  const looks = ['light', 'dark', 'high-contrast-light', 'high-contrast-dark'];
  const out = {
    $schema: 'http://json-schema.org/draft-07/schema#',
    title: 'LingXia theme',
    type: 'object',
    required: ['name', 'version'],
    additionalProperties: false,
    properties: {
      $schema: { type: 'string' },
      name: { type: 'string', minLength: 1 },
      version: { const: 1 },
      extends: { type: 'string', minLength: 1, description: '`default`, or the id of another theme beside this one; filled in at build.' },
      names: { type: 'string', minLength: 1, description: 'A design system\'s names for the steps, written into the generated tokens: a names map file (`./names.json`), or a package whose package.json declares `lingxia.names`.' },
      appearance: {
        type: 'object',
        additionalProperties: false,
        properties: Object.fromEntries(looks.map(name => [name, { $ref: '#/definitions/look' }])),
      },
      colors: {
        type: 'object',
        maxProperties: 32,
        additionalProperties: {
          type: 'object',
          required: ['light', 'dark', 'use'],
          additionalProperties: false,
          properties: {
            ...Object.fromEntries(looks.map(name => [name, color])),
            use: { enum: ['graphic', 'text', 'fill'] },
            on: { type: 'array', items: { enum: groundRoles(schema).map(role => role.name) } },
            'on-color': color,
          },
        },
      },
      accent: {
        type: 'object',
        required: ['seed'],
        additionalProperties: false,
        properties: { seed: color, derive: { type: 'boolean' } },
      },
      type: {
        type: 'object',
        additionalProperties: false,
        properties: {
          family: {
            type: 'object', additionalProperties: false,
            description: 'The faces sans-serif, serif and monospace draw in: a family the lxapp declares with @font-face, or "system".',
            properties: Object.fromEntries(['sans', 'serif', 'mono'].map(slot => [slot, { type: 'string', minLength: 1, maxLength: 64, pattern: '^[^,]+$' }])),
          },
          scale: steps('type'), leading: steps('leading'),
        },
      },
      shape: { type: 'object', additionalProperties: false, properties: { radius: steps('radius') } },
      space: { type: 'object', additionalProperties: false, properties: { unit: { type: 'number', exclusiveMinimum: 0 } } },
      motion: {
        type: 'object',
        additionalProperties: false,
        properties: {
          fast: { type: 'integer', minimum: 0 },
          base: { type: 'integer', minimum: 0 },
          slow: { type: 'integer', minimum: 0 },
          easing: { type: 'string' },
          enter: { type: 'string' },
          exit: { type: 'string' },
        },
      },
    },
    definitions: { look },
  };
  return `${JSON.stringify(out, null, 2)}\n`;
}

function themeRust(schema) {
  const roles = schema.roles;
  const variants = roles.map((role, slot) => `    /// ${role.doc}\n    ${roleVariant(role.name)} = ${slot},`).join('\n');
  const entries = roles.flatMap(role => Object.entries(role.on ?? {}).map(([background, ratio]) => ({ role, ground: ground_(background), ratio: Number(ratio).toFixed(1) })));
  const pairs = entries.filter(({ ground }) => !ground.under).map(({ role, ground, ratio }) =>
    `    (Role::${roleVariant(role.name)}, Role::${roleVariant(ground.role)}, ${ratio}),`).join('\n');
  const composites = entries.filter(({ ground }) => ground.under).map(({ role, ground, ratio }) =>
    `    (Role::${roleVariant(role.name)}, Role::${roleVariant(ground.role)}, ${ground.percent}, Role::${roleVariant(ground.under)}, ${ratio}),`).join('\n');
  return `// Generated from contracts/view/schema.json; do not edit.
//! Roles are palette slots in order; append-only.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Role {
${variants}
}

pub const ROLE_COUNT: usize = ${roles.length};

impl Role {
    pub const ALL: [Role; ROLE_COUNT] = [
${roles.map(role => `        Role::${roleVariant(role.name)},`).join('\n')}
    ];

    pub const fn name(self) -> &'static str {
        match self {
${roles.map(role => `            Role::${roleVariant(role.name)} => ${JSON.stringify(role.name)},`).join('\n')}
        }
    }

    pub fn from_name(name: &str) -> Option<Role> {
        Role::ALL.into_iter().find(|role| role.name() == name)
    }

    /// Whether a page may name it: not an internal role, only ever resolved from another, nor a host's.
    pub const fn authorable(self) -> bool {
        !self.host_only()
            && !matches!(
                self,
                ${roles.filter(role => role.internal).map(role => `Role::${roleVariant(role.name)}`).join('\n                    | ')}
            )
    }

    /// Whether only a host's theme sets it, for what the product draws around pages.
    pub const fn host_only(self) -> bool {
        matches!(self, ${roles.filter(role => role.scope === 'host').map(role => `Role::${roleVariant(role.name)}`).join(' | ')})
    }

    /// Whether an app's own color is proven on it: a page ground or a soft fill, opaque.
    pub const fn is_ground(self) -> bool {
        matches!(
            self,
            ${groundRoles(schema).map(role => `Role::${roleVariant(role.name)}`).join('\n                | ')}
        )
    }

    /// The role this one draws as inside \`surface\`: a line or \`danger\` keeps its contrast on a lifted surface, and
    /// \`surface\` and \`surface-raised\` on an overlay are the overlay.
    pub const fn under(self, surface: Role) -> Role {
        match (surface, self) {
${Object.entries(surfaceRoles(schema)).flatMap(([surface, bases]) => Object.entries(bases).map(([base, drawn]) => `            (Role::${roleVariant(surface)}, Role::${roleVariant(base)}) => Role::${roleVariant(drawn)},`)).join('\n')}
            _ => self,
        }
    }

    /// The role this one draws as where it colors text: a chart color moves until it reads.
    pub const fn as_text(self) -> Role {
        match self {
${roles.filter(role => role.internal && textOf(role, roles.map(role => role.name))).map(role => `            Role::${roleVariant(textOf(role, roles.map(role => role.name)))} => Role::${roleVariant(role.name)},`).join('\n')}
            _ => self,
        }
    }

    pub const fn tier(self) -> Tier {
        match self {
${['authored', 'fixed'].map(tier => `            ${roles.filter(role => role.tier === tier).map(role => `Role::${roleVariant(role.name)}`).join('\n            | ')} => Tier::${roleVariant(tier)},`).join('\n')}
            _ => Tier::Derived,
        }
    }
}

/// Who gives a role its color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    /// The pack writes it.
    Authored,
    /// The same in every pack unless a pack sets it.
    Fixed,
    /// Computed from the pack's authored roles unless a pack sets it.
    Derived,
}

/// (foreground, background, minimum WCAG contrast) every resolved palette meets. A translucent
/// foreground is measured laid over its background.
pub const CONTRAST: &[(Role, Role, f32)] = &[
${pairs}
];

/// (foreground, ground, the ground's alpha percent, what it is laid over, minimum WCAG contrast).
pub const COMPOSITE_CONTRAST: &[(Role, Role, u8, Role, f32)] = &[${composites && `\n${composites}\n`}];

/// (keyed scale, step): the steps each keyed scale of a pack must have, and the only ones it may have.
pub const SCALE_STEPS: &[(&str, &str)] = &[
${['type.scale', 'type.leading', 'shape.radius'].flatMap(group => schema.scales.filter(slot => slot.pack.startsWith(`${group}.`)).map(slot => `    (${JSON.stringify(group)}, ${JSON.stringify(slot.pack.slice(group.length + 1))}),`)).join('\n')}
];
`;
}

function rust(schema) {
  const tags = schema.tags.map((name, id) => `    pub const ${screaming(name)}: usize = ${id};`).join('\n');
  const fields = schema.fields.map(field => `    pub const ${screaming(field.key)}: usize = ${field.id};`).join('\n');
  const table = schema.fields.map(field => `    (${JSON.stringify(field.wire)}, ${JSON.stringify(field.kind)}),`).join('\n');
  const options = Object.entries(schema.options)
    .map(([kind, values]) => `        ${JSON.stringify(kind)} => Some(&[${values.map(value => JSON.stringify(value)).join(', ')}]),`).join('\n');
  const tagConst = name => `tag::${screaming(name)}`;
  const fieldConst = key => `field::${screaming(key)}`;
  const id = new Map(schema.fields.map(field => [field.key, field.id]));
  // The fields some style keys lower to, once each, in wire order.
  const wireFields = names => [...new Set(names.flatMap(name => [].concat(schema.style[name].wire)))].sort((a, b) => id.get(a) - id.get(b));
  const children = kind => kind.replace(/(^|-)([a-z])/g, (_, __, c) => c.toUpperCase());
  const admission = schema.tags.map(name => {
    const entry = schema.admission[name];
    return `    TagAdmission { children: Children::${children(entry.children)}, content: ${Boolean(entry.content)}, `
      + `parents: &[${[].concat(entry.parent ?? []).map(tagConst).join(', ')}], root: ${Boolean(entry.root)}, keyed: ${Boolean(entry.keyed)}, `
      + `requires: &[${(entry.requires ?? []).map(fieldConst).join(', ')}] },`;
  }).join('\n');
  const fieldAdmission = schema.fields.map(field => `    FieldAdmission { tags: ${field.tags ? `Some(&[${field.tags.map(tagConst).join(', ')}])` : 'None'}, `
    + `parents: &[${[].concat(field.parent ?? []).map(tagConst).join(', ')}] },`).join('\n');
  const states = (schema.states ?? []).map(state => `    pub const ${screaming(state.key)}: usize = ${state.id};`).join('\n');
  const stateNames = (schema.states ?? []).map(state => JSON.stringify(state.key)).join(', ');
  const stateAdmission = (schema.states ?? []).map(state => `    ${state.tags ? `Some(&[${state.tags.map(tagConst).join(', ')}])` : 'None'},`).join('\n');
  const limits = Object.keys(schema.limits).map(name => `    pub const ${screaming(name)}: usize = ${schema.limits[name]};`).join('\n');
  return `${header}//! Wire ids are dense per ABI; native validation stays independent of the JS runtime.

pub const VIEW_ABI: u32 = ${schema.viewAbi};

/// Largest integer magnitude JSON frame messages carry losslessly across IEEE-754 double and signed 64-bit decoders.
pub const MAX_FRAME_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

/// The exact View contract: a bundle loads only on a host built from the same schema.
pub const VIEW_CONTRACT: &str = ${JSON.stringify(contractHash(schema))};

/// \`haptics(kind)\`'s kinds, from Logic's \`HapticKind\`.
pub const HAPTIC_KINDS: &[&str] = &[${hapticKinds().map(kind => JSON.stringify(kind)).join(', ')}];

/// Wire tag ids.
pub mod tag {
${tags}
}

/// Wire field ids.
pub mod field {
${fields}
}

/// Wire state-style ids (carried inside \`field::STATE_STYLES\`).
pub mod state {
${states}
    pub const COUNT: usize = ${(schema.states ?? []).length};
}

pub const TAGS: &[&str] = &[${schema.tags.map(name => JSON.stringify(name)).join(', ')}];

pub const STATES: &[&str] = &[${stateNames}];

/// The tags each state style applies to (\`None\`: every tag), indexed by state id.
pub const STATE_ADMISSION: &[Option<&'static [usize]>] = &[
${stateAdmission}
];

/// Wire name and value kind, indexed by field id.
pub const FIELDS: &[(&str, &str)] = &[
${table}
];

/// Enumerated values accepted for an option-valued field kind.
pub fn options(kind: &str) -> Option<&'static [&'static str]> {
    match kind {
${options}
        _ => None,
    }
}

/// Page-wide bounds both sides of the wire enforce.
pub mod limits {
${limits}
}

${environmentRust(schema)}

${environmentStruct(schema)}

/// What a wire tag may contain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Children {
    /// A leaf.
    None,
    /// A leaf carrying inline text.
    Text,
    /// Inline text, or noninteractive content descendants.
    Content,
    Any,
    /// Virtual list row wrappers.
    Rows,
    /// Inline text, or only run tags whose admission names this tag among its parents.
    Runs,
}

#[derive(Clone, Copy, Debug)]
pub struct TagAdmission {
    pub children: Children,
    /// May sit inside a \`Children::Content\` control.
    pub content: bool,
    /// The tags it may sit directly under; empty for any.
    pub parents: &'static [usize],
    pub root: bool,
    /// Requires a non-empty key.
    pub keyed: bool,
    pub requires: &'static [usize],
}

/// Indexed by tag id.
pub const TAG_ADMISSION: &[TagAdmission] = &[
${admission}
];

/// The tags a field applies to (\`None\`: every tag) and the parent tags it requires (empty: any).
#[derive(Clone, Copy, Debug)]
pub struct FieldAdmission {
    pub tags: Option<&'static [usize]>,
    pub parents: &'static [usize],
}

/// Indexed by field id.
/// Scale slots by wire index, with their family and their JSON pointer into a serialized pack
/// (empty for none); append-only like field ids.
pub const SCALES: &[(&str, &str, &str)] = &[
${schema.scales.map(slot => `    (${JSON.stringify(slot.name)}, ${JSON.stringify(slot.family)}, ${JSON.stringify(slot.pack ? `/${slot.pack.replaceAll('.', '/')}` : '')}),`).join('\n')}
];

/// What a slider part record may carry: the wire fields of the \`part\` style group.
pub const PART_FIELDS: &[usize] = &[${wireFields(schema.styleGroups.part).map(fieldConst).join(', ')}];
/// What a \`display: contents\` view refuses: every style's wire fields but its inherited text and
/// \`display\`, and the box fields lowering derives from them.
pub const CONTENTS_REFUSED: &[usize] = &[${[...new Set([
    ...wireFields(Object.keys(schema.style).filter(name => schema.style[name].group !== 'text' && name !== 'display')),
    ...schema.fields.filter(field => ['dimension-percent', 'dimension-auto', 'sizing-keyword', 'dimension-ch'].includes(field.kind)
      || ['padding', 'borderWidth', 'bleed'].includes(field.key)).map(field => field.key),
  ])].sort((a, b) => id.get(a) - id.get(b)).map(fieldConst).join(', ')}];
/// Paint-only fields a state delta may carry: the wire fields of every \`paint\` style.
pub const FOCUS_PAINT_FIELDS: &[usize] = &[${wireFields(Object.keys(schema.style).filter(name => schema.style[name].paint)).map(fieldConst).join(', ')}];
/// Absolute dimension fields paired with their percentage forms.
pub const DIMENSIONS: [(usize, usize); 6] = [
    (${fieldConst('width')}, ${fieldConst('widthPercent')}),
    (${fieldConst('height')}, ${fieldConst('heightPercent')}),
    (${fieldConst('minWidth')}, ${fieldConst('minWidthPercent')}),
    (${fieldConst('minHeight')}, ${fieldConst('minHeightPercent')}),
    (${fieldConst('maxWidth')}, ${fieldConst('maxWidthPercent')}),
    (${fieldConst('maxHeight')}, ${fieldConst('maxHeightPercent')}),
];
/// Top, right, bottom, left.
pub const PADDING_EDGES: [usize; 4] = [${['paddingTop', 'paddingRight', 'paddingBottom', 'paddingLeft'].map(fieldConst).join(', ')}];
/// Top, right, bottom, left.
pub const BORDER_EDGES: [usize; 4] = [${['borderTopWidth', 'borderRightWidth', 'borderBottomWidth', 'borderLeftWidth'].map(fieldConst).join(', ')}];
/// Top-left, top-right, bottom-right, bottom-left.
pub const RADIUS_CORNERS: [usize; 4] = [${['radiusTopLeft', 'radiusTopRight', 'radiusBottomRight', 'radiusBottomLeft'].map(fieldConst).join(', ')}];
/// The slider parts, in drawing order.
pub const PARTS: [usize; 4] = [${['trackStyle', 'secondaryStyle', 'rangeStyle', 'thumbStyle'].map(fieldConst).join(', ')}];

/// Fields that take a \`[slot, times, plus]\` reference, by the family of the slot.
pub const SCALED_FIELDS: &[(&str, &[usize])] = &[
${Object.entries(schema.scaledFields).map(([family, keys]) => `    (${JSON.stringify(family)}, &[${keys.map(fieldConst).join(', ')}]),`).join('\n')}
];
/// Every field a scaled family lists; decode resolves array values of these only.
pub const SCALE_STEP_FIELDS: &[usize] = &[${[...new Set(Object.values(schema.scaledFields).flat())].sort((a, b) => id.get(a) - id.get(b)).map(fieldConst).join(', ')}];

pub const FIELD_ADMISSION: &[FieldAdmission] = &[
${fieldAdmission}
];
`;
}

function lxappLimits(schema) {
  return `${header}//! GPU page resource bounds lxapp enforces before bytes reach the View.

/// Largest encoded image a GPU page may load.
pub(crate) const IMAGE_BYTES: usize = ${schema.limits.imageBytes};
/// Longest image source string.
pub(crate) const SOURCE_BYTES: usize = ${schema.limits.sourceBytes};
`;
}

/** Per element, the wire field an authored prop arrives as where the names differ, for `@lingxia/view/testing`. */
function testingFields(schema) {
  const byTag = {};
  for (const entry of schema.fields) {
    if (entry.key === entry.wire || !Array.isArray(entry.tags)) continue;
    for (const tag of entry.tags) (byTag[tag] ??= {})[entry.wire] = entry.key;
  }
  const sorted = Object.fromEntries(Object.keys(byTag).sort().map(tag => [tag, Object.fromEntries(Object.entries(byTag[tag]).sort())]));
  return `${header}export const fieldFor = ${JSON.stringify(sorted)};\n`;
}

// Keys that only document or stage the schema (and the diagnostics table); every other key shapes what a bundle and its host exchange.
const DOC_KEYS = new Set(['doc', 'childrenDoc', 'fieldDocs', 'preview']);
const withoutDocs = value => Array.isArray(value) ? value.map(withoutDocs)
  : value && typeof value === 'object' ? Object.fromEntries(Object.keys(value).sort().filter(key => !DOC_KEYS.has(key)).map(key => [key, withoutDocs(value[key])]))
  : value;
/** The exact View contract a bundle and its host must share: a hash of the schema without its docs. */
export const contractHash = ({ propDocs, errors, ...schema }) => createHash('sha256').update(JSON.stringify(withoutDocs(schema))).digest('hex').slice(0, 16);

function wire(schema) {
  const options = schema.fields.filter(field => schema.options[field.kind]).map(field => [field.key, schema.options[field.kind]]);
  return `${header}export const viewAbi = ${schema.viewAbi};
export const viewContract = ${JSON.stringify(contractHash(schema))};
export const tags = ${object(schema.tags.map((name, id) => [name, id]))};
export const field = ${object(schema.fields.map(field => [field.key, field.id]))};
export const state = ${object((schema.states ?? []).map(state => [state.key, state.id]))};
export const fieldOptions = ${object(options)};
`;
}

const pascal = name => name.replace(/(^|-)([a-z])/g, (_, __, c) => c.toUpperCase());

function validateAuthor(schema) {
  const keys = new Set(schema.fields.map(field => field.key));
  for (const [name, entry] of Object.entries(schema.style))
    for (const target of [entry.wire].flat())
      if (!keys.has(target)) throw Error(`schema.json: style ${name} lowers to unknown field ${target}`);
  for (const [name, element] of Object.entries(schema.elements)) {
    if (!schema.tags.includes(element.wire)) throw Error(`schema.json: element ${name} uses unknown tag ${element.wire}`);
    elementStyle(schema, element);
    // `on<Prop>Change` for a prop the element writes back (open, snapIndex) takes the bare value; every
    // other handler, and every awaited `<x>Action` callback, takes one named event.
    const props = { ...element.props, ...element.component?.props };
    for (const [prop, { type }] of Object.entries(props)) {
      const written = prop.match(/^on([A-Z]\w*)Change$/)?.[1];
      const value = written && Object.hasOwn(props, written[0].toLowerCase() + written.slice(1));
      if ((/^on[A-Z]/.test(prop) || /[a-z]Action$/.test(prop)) && !value && !/^\(event: \w+Event\) =>/.test(type))
        throw Error(`schema.json: ${name} ${prop} must take one named event: (event: XEvent) => ...`);
    }
  }
}

const propName = prop => /^[A-Za-z_$][\w$]*$/.test(prop) ? prop : JSON.stringify(prop);
// TypeScript reads a JSDoc comment only when it starts a line.
const jsdoc = entry => entry?.doc ? `\n  /** ${entry.doc} */ ` : '';
const member = (prop, entry) => `${jsdoc(entry)}${propName(prop)}${entry.required ? '' : '?'}: ${entry.type};`;
// A prop a form refuses keeps its doc, so the hover of a union member still has one.
const refused = (prop, entry) => `${jsdoc(entry)}${propName(prop)}?: never;`;
// Members join with spaces, and a member's doc starts a line: no line ends in one.
const tidy = union => union.replace(/ +\n/g, '\n');

/** `(without the key: its props never) | (one member per form of the key)`. */
function traitUnion(element, entry) {
  const own = prop => element.props[prop];
  const keyType = own(entry.key).type;
  const props = entry.props.filter(own);
  const turned = (entry.refuses ?? []).filter(own);
  // A prop the key retypes: the element's type without the key, the trait's with it.
  const retyped = Object.keys(entry.types ?? {}).filter(own);
  const required = prop => entry.requires?.includes(prop) ? { ...own(prop), required: true } : own(prop);
  const absent = `{ ${jsdoc(own(entry.key))}${propName(entry.key)}?: ${/\bboolean\b/.test(keyType) ? 'false | undefined' : 'undefined'}; ${[...props.map(prop => refused(prop, own(prop))), ...turned.map(prop => member(prop, own(prop))), ...retyped.map(prop => member(prop, own(prop)))].join(' ')} }`;
  const forms = entry.forms ?? [{ values: null }];
  const present = forms.map(form => `{ ${jsdoc(own(entry.key))}${propName(entry.key)}: ${form.values ? form.values.map(value => JSON.stringify(value)).join(' | ') : keyType}; ${[...props.map(prop => form.without?.[prop] ? refused(prop, own(prop)) : member(prop, required(prop))), ...turned.map(prop => refused(prop, own(prop))), ...retyped.map(prop => member(prop, { ...own(prop), type: entry.types[prop] }))].join(' ')} }`);
  // Absent last and the widest form just before it: TypeScript blames the last member a
  // mistake comes closest to, so `open` alone asks for `popover`, not for `popover="manual"`.
  return tidy(`(${[...present.reverse(), absent].join(' | ')})`);
}

/** `(one member per prop with its companions, the others never) | (none set)`. */
function exclusiveUnion(element, entry) {
  const companions = prop => entry.with?.[prop] ?? [];
  const never = props => props.map(prop => refused(prop, element.props[prop])).join(' ');
  const all = [...entry.props, ...entry.props.flatMap(companions)];
  const one = prop => `{ ${member(prop, { ...element.props[prop], required: true })} ${companions(prop).map(other => member(other, { ...element.props[other], required: true })).join(' ')} ${never(all.filter(other => other !== prop && !companions(prop).includes(other)))} }`;
  // `orElse`: with none of the group set, that prop is required.
  const none = `{ ${never(all)}${entry.orElse ? ` ${member(entry.orElse, { ...element.props[entry.orElse], required: true })}` : ''} }`;
  return tidy(`(${[...entry.props.map(one).reverse(), none].join(' | ')})`);
}

/** The roles `<tag>` may carry: every role whose rules all admit it. */
function rolesOn(schema, table, tag) {
  return schema.options.role.filter(name => (table.elementRole[tag]?.roles.includes(name) ?? true)
    && (table.role[name] ?? []).every(rule => !rule.tags || rule.tags.includes(tag)));
}

// One line per style group, shown on hover over `StyleGroup.<Name>`.
const styleGroupDocs = {
  box: 'Size, margin, position, placement as an item, opacity, background, border, shadow, filters and transforms.',
  padding: 'Padding, physical and flow-relative.',
  direction: 'The main axis of a flex container.',
  align: 'How a container aligns its children.',
  flex: 'Whether a flex container wraps.',
  gap: 'Space between children.',
  grid: 'Grid tracks and auto placement.',
  text: 'Text color, font, line height, spacing, alignment, decoration, wrapping and selection; inherited.',
  textBlock: 'Line clamping, overflow and clipping a background to the text.',
  scroll: 'Which axes scroll.',
  overscroll: 'Overscroll hand-off and snapping.',
  editor: 'The placeholder color of an editor.',
  parts: 'The parts of a control.',
  media: 'How an image or video fits its box.',
  imagePlacement: 'Where a fitted image or video sits in its box.',
  accent: 'The accent color of a control.',
  ellipsis: 'How cut text ends.',
  run: 'Color, font and decoration of a run inside text.',
};

/** The authored keys of each style group, named as \`elements.*.style\` names them. */
function styleGroupKeys(schema) {
  const groups = new Map();
  for (const name of new Set(Object.values(schema.elements).flatMap(element => element.style))) {
    if (!styleGroupDocs[name]) throw Error(`generate.mjs: style group ${name} needs a line in styleGroupDocs`);
    groups.set(name, elementStyle(schema, { style: [name] }).filter(key => !schema.style[key].internal));
  }
  return groups;
}

/** The `BRIDGE_*` codes of the WebView bridge's `BRIDGE_ERROR`, their one definition. */
/** Logic's `HapticKind` union, the one definition View's type, runtime and Rust enum are generated or checked from. */
function hapticKinds() {
  const path = join(repositoryRoot, 'crates/lingxia-logic/src/public_types.rs');
  const union = /type HapticKind = r#*"([^"]*)"#*;/.exec(readFileSync(path, 'utf8').replace(/\r\n/g, '\n'))?.[1];
  const kinds = union?.split('|').map(part => /^\s*'([a-z]+)'\s*$/.exec(part)?.[1]);
  if (!kinds?.length || kinds.some(kind => !kind)) throw Error(`${path}: type HapticKind not found`);
  return kinds;
}

function bridgeErrorCodes() {
  const path = join(repositoryRoot, 'packages/lingxia-webview/src/bridge/types.ts');
  const file = ts.createSourceFile(path, readFileSync(path, 'utf8').replace(/\r\n/g, '\n'), ts.ScriptTarget.ES2020, true);
  let codes;
  const visit = node => {
    if (ts.isVariableDeclaration(node) && node.name.getText() === 'BRIDGE_ERROR') {
      const literal = ts.isAsExpression(node.initializer) ? node.initializer.expression : node.initializer;
      codes = literal.properties.map(property => property.initializer.text);
    }
    ts.forEachChild(node, visit);
  };
  visit(file);
  if (!codes?.length) throw Error(`${path}: BRIDGE_ERROR not found`);
  return codes;
}

function authoring(source, api) {
  const schema = documented(source);
  const table = rules(schema), common = commonProps(api);
  const styleMember = (key, indent) => `${indent}/** ${schema.style[key].doc} */\n${indent}${key}?: ${schema.style[key].type};`;
  const style = Object.keys(schema.style).filter(key => !schema.style[key].internal).map(key => styleMember(key, '  ')).join('\n');
  const styleGroups = styleGroupKeys(schema);
  const groupName = name => `StyleGroup.${pascal(name)}`;
  const groupTypes = [...styleGroups].filter(([, keys]) => keys.length).map(([name, keys]) =>
    `  /** ${styleGroupDocs[name]} */\n  export interface ${pascal(name)} {\n${keys.map(key => styleMember(key, '    ')).join('\n')}\n  }`).join('\n');
  const lines = [];
  for (const [name, element] of Object.entries(schema.elements)) {
    const type = pascal(name);
    const accepted = [...new Set(element.style)].filter(group => styleGroups.get(group).length);
    lines.push(`export type ${type}Style = ${accepted.length ? accepted.map(groupName).join(' & ') : '{}'};`);
    const children = { any: 'Child', content: 'Child', text: 'TextChild', runs: 'RunChild', none: 'never' }[element.children];
    // A run takes only its run props, so `<span id>` and `<link className>` fail in tsc.
    const runOnly = table.run[name] ? common.filter(prop => !table.run[name].includes(prop) && prop !== 'style' && prop !== 'children') : [];
    // A role the rules keep off this element fails in tsc, not at render.
    const allowed = schema.options.role.filter(role => rolesOn(schema, table, name).includes(role)), narrowed = allowed.length < schema.options.role.length && !runOnly.includes('role');
    if (narrowed) lines.push(`/** The roles a \`<${name}>\` takes; \`lingxia api role\` says where the others go. */`,
      `export type ${type}Role = ${allowed.length ? allowed.map(entry => JSON.stringify(entry)).join(' | ') : 'never'};`);
    const role = narrowed ? `role?: ${type}Role; ` : '';
    // An element's own prop of a common name (`<canvas ref>`) replaces the common one.
    const omitted = ['style', 'children', ...(narrowed ? ['role'] : []), ...runOnly, ...common.filter(prop => Object.hasOwn(element.props, prop) && prop !== 'style' && prop !== 'children')];
    // A trait's key and props move out of the flat props into a union: without the key they are `never`.
    const traits = Object.values(table.trait).filter(entry => entry.on.includes(name) && typedTrait(element, entry));
    const groups = Object.values(table.exclusive).filter(entry => entry.on.includes(name));
    const traitProps = new Set([...traits.flatMap(entry => [entry.key, ...entry.props, ...(entry.refuses ?? []), ...Object.keys(entry.types ?? {})]), ...groups.flatMap(entry => [...entry.props, ...Object.values(entry.with ?? {}).flat()])]);
    const flat = Object.entries(element.props).filter(([prop]) => !traitProps.has(prop)).map(([prop, entry]) => member(prop, entry));
    // A prop whose own rules here refuse others (`<button to>`): with it they are `never`, and so are the roles it refuses.
    const keyed = Object.entries(schema.rules?.prop ?? {}).filter(([prop, list]) => element.props[prop] && list.some(rule => rule.on?.includes(name) && rule.without))
      .map(([prop, list]) => {
        const own = list.filter(rule => rule.on?.includes(name));
        const refusedProps = [...new Set(own.flatMap(rule => rule.without ?? []))];
        const refusedRoles = own.flatMap(rule => rule.not?.role ?? []);
        const roles = allowed.filter(entry => !refusedRoles.includes(entry));
        return `({ ${propName(prop)}?: undefined } | { ${member(prop, { ...element.props[prop], required: true })} role?: ${roles.length ? roles.map(entry => JSON.stringify(entry)).join(' | ') : 'never'}; `
          + `${refusedProps.map(other => refused(other, element.props[other])).join(' ')} })`;
      });
    const unions = [...traits.map(entry => traitUnion(element, entry)), ...groups.map(entry => exclusiveUnion(element, entry)), ...keyed.map(tidy)].join(' & ');
    const base = tidy(`Omit<Props, ${omitted.map(prop => JSON.stringify(prop)).join(' | ')}> & { ${role}style?: ${type}Style; ${element.childrenDoc ? `\n  /** ${element.childrenDoc} */\n  ` : ''}children?: ${children};${flat.join('')}\n}${unions ? ` & ${unions}` : ''}`);
    const binding = element.binding;
    // An element behind a component keeps its wire props off the public surface.
    const props = element.component ? `type ${type}ElementProps` : `export type ${type}Props`;
    // The open forms: a dialog takes `open` or `bind`; a popover may take neither.
    const open = element.open === 'required' ? ' & OpenProps' : element.open === 'optional' ? ' & (OpenProps | { bind?: never; open?: boolean })' : '';
    if (binding) {
      // The binding forms are api.d.ts's `BindingProps` and `RangeBindingProps`, which name these props.
      if (binding.event !== 'onChange' || (binding.end && binding.end !== 'onChangeEnd') || (binding.pair && (binding.pair.values !== 'values' || binding.pair.labels !== 'thumbLabels')))
        throw Error(`schema.json: ${name}'s binding must be onChange (onChangeEnd, values, thumbLabels) as BindingProps names them`);
      const single = `BindingProps<${binding.type}>`;
      lines.push(`${props} = ${base}${open} & ${binding.pair
        ? `((${single} & { values?: never; thumbLabels?: never${binding.end ? `; onChangeEnd?: (value: ${binding.type}) => void` : ''} }) | RangeBindingProps)`
        : binding.end ? `${single} & { onChangeEnd?: (value: ${binding.type}) => void }` : single};`);
    } else lines.push(`${props} = ${base}${open};`);
    // A component's props over the element's, generic in its item type.
    if (element.component) lines.push(`export interface ${element.component.name}Props<T> extends Omit<${type}ElementProps, ${element.component.replaces.map(prop => JSON.stringify(prop)).join(' | ')}> {`,
      ...Object.entries(element.component.props).map(([prop, entry]) => member(prop, entry).slice(1)), '}');
  }
  // An element behind a component (`<List>`) is not written as JSX.
  const intrinsics = Object.entries(schema.elements).filter(([, element]) => !element.component).map(([name]) => `    ${JSON.stringify(name)}: ${pascal(name)}Props;`).join('\n');
  return `${header}${api.replace(/^\/\/.*\n/gm, '')}
/** A transport failure any call can reject with, as the WebView bridge's \`BRIDGE_ERROR\` defines it. */
export type BridgeErrorCode = ${bridgeErrorCodes().map(code => JSON.stringify(code)).join(' | ')};
/** A haptic pulse, as Logic's \`lx.device.haptics\` names it: \`selection\` is the light tick for a value that snapped; \`short\` and \`long\` are vibrations. */
export type HapticKind = ${hapticKinds().map(kind => JSON.stringify(kind)).join(' | ')};

/** The page's environment (\`view.env\`): read-only, and a change re-renders the page. */
export interface Env {
${Object.entries(schema.environment).filter(([, entry]) => !entry.internal).map(([key, entry]) => `${entry.doc ? `  /** ${entry.doc} */\n` : ''}  readonly ${key}${entry.absent ? '?' : ''}: ${entry.type};`).join('\n')}
}

/** A theme color role; it resolves per appearance, so \`dark:\` is never needed on one. */
export type ColorRole = ${pageRoles(schema).map(role => JSON.stringify(role.name)).join(' | ')};
/** A color the app's theme names, optionally at an alpha percent (\`'app.trend-up'\`, \`'app.trend-up/40'\`). */
export type AppColor = \`app.\${string}\`;
/** A CSS named color; any case is taken. */
export type NamedColor = ${Object.keys(namedColors).map(name => JSON.stringify(name)).join(' | ')};
/** A CSS system color; each is a theme role (\`Canvas\` is \`canvas\`), so it follows light and dark. */
export type SystemColor = ${Object.keys(systemColors).map(name => JSON.stringify(casedSystemColor(name))).join(' | ')};
/**
 * Any CSS color: hex (3, 4, 6 or 8 digits), a named or system color, \`transparent\`,
 * \`currentColor\`, a color function, \`light-dark()\` or \`color-mix()\`; or a theme role, a role at an
 * alpha percent (\`'accent/12'\`) or an app color. A role, an app color or a \`light-dark()\` or
 * \`color-mix()\` of them follows light and dark; a fixed color paints as written in every look.
 * Wide gamut maps to sRGB. Relative color syntax is not supported.
 */
export type Color = ColorRole | \`\${ColorRole}/\${number}\` | AppColor | NamedColor | SystemColor | "transparent" | "currentColor" | \`#\${string}\`
  | \`\${"rgb" | "rgba" | "hsl" | "hsla" | "hwb" | "lab" | "lch" | "oklab" | "oklch" | "color" | "color-mix" | "light-dark"}(\${string})\`;
/** A generic family: \`sans-serif\`, \`serif\` and \`monospace\` are the theme's faces; \`system-ui\` and \`ui-*\` the platform's. */
export type GenericFamily = ${genericFamilies.map(name => JSON.stringify(name)).join(' | ')};
/** 1 to 1000, a keyword, or \`bolder\`/\`lighter\` than the parent. */
export type FontWeight = number | "normal" | "bold" | "bolder" | "lighter";
/** A number of px, a length (\`em\` and \`%\` of the parent's size), or an absolute or relative keyword. */
export type FontSize = number | \`\${number}\${"px" | "pt" | "em" | "rem" | "%"}\` | "xx-small" | "x-small" | "small" | "medium" | "large" | "x-large" | "xx-large" | "xxx-large" | "smaller" | "larger";

/** CSS-named style; each element accepts the subset its \`*Style\` type lists. */
export interface Style {
${style}
}

/** Style keys by group; each element's \`*Style\` joins the groups it accepts. */
export namespace StyleGroup {
${groupTypes}
}

${lines.join('\n')}

/** The JSX types \`@lingxia/view/jsx-runtime\` names for \`jsxImportSource: "@lingxia/view"\`. */
export namespace JSX {
  type ElementType = keyof IntrinsicElements | ((props: any) => ComponentResult);
  interface Element { readonly __ui: unique symbol }
  interface IntrinsicAttributes {
    key?: string | number;
    /** This subtree reads the same in every language, so it needs no catalog key; build-time only. */
    translate?: "no";
  }
  interface ElementChildrenAttribute { children: {} }
  interface IntrinsicElements {
${intrinsics}
  }
}

// Only declarations written \`export\` are public: the brand consts are types' keys, not values.
export {};
`;
}

/** Member names of `interface Props` in api.d.ts: the props every element accepts. */
function commonProps(api) {
  const file = ts.createSourceFile('api.d.ts', api, ts.ScriptTarget.ES2020, true);
  const names = [];
  const visit = node => {
    if (ts.isInterfaceDeclaration(node) && node.name.text === 'Props')
      for (const member of node.members) if (ts.isPropertySignature(member)) names.push(ts.isStringLiteral(member.name) ? member.name.text : member.name.getText(file));
    ts.forEachChild(node, visit);
  };
  visit(file);
  if (!names.length) throw Error('api.d.ts: interface Props not found');
  return names;
}

function contract(schema, common) {
  const elements = Object.fromEntries(Object.entries(schema.elements).map(([name, element]) => [name, {
    wire: element.wire,
    children: element.children,
    style: elementStyle(schema, element),
    props: Object.fromEntries(Object.entries(element.props).map(([prop, entry]) => [prop, Boolean(entry.required)])),
    ...(element.binding ? { binding: element.binding } : {}),
    ...(element.open ? { open: element.open } : {}),
    ...(element.component ? { component: element.component.name } : {}),
  }]));
  const style = Object.fromEntries(Object.entries(schema.style).map(([name, entry]) => [name, {
    lower: entry.lower, wire: entry.wire, ...(entry.paint ? { paint: true } : {}), ...(entry.internal ? { internal: true } : {}),
  }]));
  const css = {}, keywords = {};
  for (const [name, entry] of Object.entries(schema.style)) {
    for (const property of [entry.css ?? []].flat()) {
      if (css[property]) throw Error(`schema.json: css ${property} sets both ${css[property]} and ${name}`);
      css[property] = name;
    }
    const literals = entry.type.split('|').map(part => part.trim());
    if (literals.every(part => /^"[^"]*"$/.test(part))) keywords[name] = literals.map(part => JSON.parse(part));
  }
  const admission = {
    tags: schema.admission,
    fields: Object.fromEntries(schema.fields.filter(field => field.tags).map(field => [field.key, field.tags])),
    states: Object.fromEntries((schema.states ?? []).filter(state => state.tags).map(state => [state.key, state.tags])),
  };
  return `${header}// Element admission and the author-style lowering table.
export const elements = ${JSON.stringify(elements)};
/** An element kind by name. */
export const kindOf = name => Object.hasOwn(elements, name) ? elements[name] : undefined;
export const style = ${JSON.stringify(style)};
/** What a \`display: contents\` view may carry: its inherited text styles and \`display\`. */
export const contentsStyle = ${JSON.stringify(Object.keys(schema.style).filter(name => schema.style[name].group === 'text' || name === 'display'))};
/** Page-wide bounds native decode enforces too. */
export const limits = ${JSON.stringify(schema.limits)};
/** Wire-tag nesting and the tags each restricted field applies to. */
export const admission = ${JSON.stringify(admission)};
/** CSS longhand to the author style key it sets. */
export const css = ${JSON.stringify(css)};
/** Keyword-valued style keys and the author values they accept. */
export const keywords = ${JSON.stringify(keywords)};
/** Enumerated values by option kind. */
export const options = ${JSON.stringify(schema.options)};
/** \`haptics(kind)\`'s kinds, from Logic's \`HapticKind\`. */
export const hapticKinds = ${JSON.stringify(hapticKinds())};
/** Props every element accepts, read from \`interface Props\` in contracts/view/api.d.ts. */
export const commonProps = ${JSON.stringify(common)};
/** Per element, the props whose string a reader sees or hears, so a translation owns it. */
export const textProps = ${JSON.stringify(Object.fromEntries(Object.entries(schema.elements).map(([name, element]) => [name, Object.keys(element.props).filter(prop => element.props[prop].text)]).filter(([, props]) => props.length)))};
/** Authoring admission the wire does not carry: where a role goes, and what an element's role allows. */
export const authoringRules = ${JSON.stringify(rules(schema, common))};
/** Color roles a page may name, in palette-slot order. */
export const roles = ${JSON.stringify(pageRoles(schema).map(role => role.name))};
/** Color roles only a host's theme sets, for what the product draws around pages. */
export const hostRoles = ${JSON.stringify(schema.roles.filter(role => role.scope === 'host').map(role => role.name))};
/** What a lifted surface hands its contents: surface → { role → the role it draws as there }. */
export const surfaceRoles = ${JSON.stringify(surfaceRoles(schema))};
/** Scale slots in wire order: a \`[slot, times, plus]\` reference names one by index. */
export const scales = ${JSON.stringify(schema.scales.map(({ name, family }) => ({ name, family })))};
/** Each slot's value in the built-in pack: where a step cannot follow the pack, it takes this. */
export const scaleDefaults = ${JSON.stringify(scaleDefaults(schema))};
/** Scale family to the wire fields whose fields take its references. */
export const scaledFields = ${JSON.stringify(schema.scaledFields)};
`;
}

// Native session tests evaluate the real runtime without the page compiler; the
// bundle reads generated modules from this generation, not from disk.
async function nativeTestRuntime(generated) {
  const entry = `import * as ui from './src/internal.js'; import { publishHost } from './src/host.js'; Object.assign(globalThis, ui, { __lingxiaPublish: publishHost });`;
  const fresh = new Map(Object.entries(generated).map(([path, contents]) => [join(repositoryRoot, path), contents]));
  // Checkpointed as the page compiler links it: a stopped page keeps the state its cleanup would
  // clear, and the WebGPU binding's own functions take none.
  const { boundedRuntime, insertCheckpoints, isBoundedModule, markBounded } = await import(pathToFileURL(join(packageRoot, 'compiler/checkpoints.mjs')).href);
  const plugin = { name: 'fresh-contract', setup(builder) {
    builder.onResolve({ filter: /generated\/[^/]+\.js$/ }, ({ path, resolveDir }) => ({ path: resolve(resolveDir, path) }));
    builder.onLoad({ filter: /generated[\\/][^\\/]+\.js$/ }, async ({ path }) => {
      if (!fresh.has(path)) return undefined;
      const contents = fresh.get(path);
      return { contents: await isBoundedModule(path) ? markBounded(contents) : contents, loader: 'js' };
    });
  } };
  const result = await build({ stdin: { contents: entry, resolveDir: packageRoot }, bundle: true, write: false, format: 'iife',
    // Module comments name the linked path, not where a symlinked node_modules happens to point.
    target: 'es2020', legalComments: 'none', preserveSymlinks: true, absWorkingDir: packageRoot, plugins: [plugin, boundedRuntime] });
  return header + insertCheckpoints(result.outputFiles[0].text).code;
}

/** The WebGPU round-trip cases, encoded by the runtime's encoder, for the Rust decoder's test. */
async function webgpuCases(generated) {
  const entry = `import { publish } from './tests/support/webgpu-cases.mjs'; publish();`;
  const fresh = new Map(Object.entries(generated).map(([path, contents]) => [join(repositoryRoot, path), contents]));
  const plugin = { name: 'fresh-contract', setup(builder) {
    builder.onLoad({ filter: /generated[\\/][^\\/]+\.js$/ }, ({ path }) => fresh.has(path) ? { contents: fresh.get(path), loader: 'js' } : undefined);
  } };
  const result = await build({ stdin: { contents: entry, resolveDir: packageRoot }, bundle: true, write: false, format: 'iife',
    target: 'es2020', legalComments: 'none', preserveSymlinks: true, absWorkingDir: packageRoot, plugins: [plugin] });
  return '// Generated from contracts/view/webgpu-stream.json; do not edit.\n' + result.outputFiles[0].text;
}

const constant = name => screaming(name).replace(/__+/g, '_');

// The Android adapter maps the semantic projection with these names only.
function androidSemantics(schema) {
  const { roles, liveRegions, events, actions, keys } = schema.semantics;
  const lines = [
    ...roles.map(role => `    public static final String ROLE_${constant(role)} = ${JSON.stringify(role)};`),
    ...liveRegions.map(kind => `    public static final String LIVE_${constant(kind)} = ${JSON.stringify(kind)};`),
    ...events.map(kind => `    public static final String EVENT_${constant(kind)} = ${JSON.stringify(kind)};`),
    ...actions.map(kind => `    public static final String ACTION_${constant(kind)} = ${JSON.stringify(kind)};`),
    ...Object.entries(keys).map(([name, key]) => `    public static final String KEY_${constant(name)} = ${JSON.stringify(key)};`),
  ];
  return `${header}package com.lingxia.view.generated;

/** Semantic node roles, live-region kinds, event kinds and JSON keys of the shared projection. */
public final class GpuSemantics {
    private GpuSemantics() {}

${lines.join('\n')}
}
`;
}

// Raw-value enums, so an adapter can switch over a role exhaustively.
function swiftSemantics(schema) {
  const { roles, liveRegions, events, actions, keys } = schema.semantics;
  const keywords = new Set(['switch', 'default', 'case', 'class', 'enum', 'in', 'is', 'as', 'func', 'let', 'var', 'return', 'import', 'protocol', 'struct', 'self', 'Self', 'true', 'false', 'nil', 'where', 'while', 'for', 'if', 'else', 'do', 'repeat', 'break', 'continue', 'guard', 'throw', 'throws', 'try', 'operator', 'static', 'public', 'private', 'internal', 'extension', 'subscript', 'init', 'deinit', 'any', 'Any', 'Type']);
  const camel = name => name.replace(/[-_]([a-z])/g, (_, letter) => letter.toUpperCase());
  const member = (name, value) => {
    const id = keywords.has(camel(name)) ? `\`${camel(name)}\`` : camel(name);
    return camel(name) === value ? `        case ${id}` : `        case ${id} = ${JSON.stringify(value)}`;
  };
  const block = (name, doc, entries) => `    /// ${doc}\n    public enum ${name}: String, Sendable, CaseIterable {\n${entries.map(([key, value]) => member(key, value)).join('\n')}\n    }`;
  return `${header}/// Semantic node roles, live-region kinds, event kinds and JSON keys of the shared projection.
public enum GpuSemantics {
${[
    block('Role', 'A semantic node\'s role.', roles.map(role => [role, role])),
    block('LiveRegion', 'How a live region announces a change.', liveRegions.map(kind => [kind, kind])),
    block('Event', 'An event the projection raises.', events.map(kind => [kind, kind])),
    block('Action', 'An action a node offers besides activation.', actions.map(kind => [kind, kind])),
    block('Key', 'A JSON key of a semantic node.', Object.entries(keys)),
  ].join('\n\n')}
}
`;
}

// Editor attributes the Android input connection maps onto EditorInfo and autofill.
function androidInput(schema) {
  const { autofill, keys } = schema.input;
  const options = kind => schema.options[kind].map(value => `    public static final String ${kind === 'enter-key-hint' ? 'ENTER' : kind === 'auto-capitalize' ? 'CAPITALIZE' : 'KEYBOARD'}_${constant(value)} = ${JSON.stringify(value)};`);
  const hints = Object.entries(autofill).map(([token, hint]) => `            case ${JSON.stringify(token)}: return ${JSON.stringify(hint)};`);
  return `${header}package com.lingxia.view.generated;

/** Editor keyboards, IME actions, capitalization, autofill hints and snapshot keys. */
public final class GpuInput {
    private GpuInput() {}

${[...options('input-keyboard'), ...options('enter-key-hint'), ...options('auto-capitalize'),
  ...Object.entries(keys).map(([name, key]) => `    public static final String KEY_${constant(name)} = ${JSON.stringify(key)};`)].join('\n')}

    /** The core's editor limits; an input mirror holds itself to them. */
${['editorTextBytes', 'inputRequestBytes', 'inputBatchEdits', 'clipboardItems', 'pasteHtmlBytes', 'pasteRequestBytes', 'transferFiles'].map(name => `    public static final int LIMIT_${constant(name)} = ${schema.limits[name]};`).join('\n')}

    /** The Android autofill hint for an HTML autocomplete token, or null. */
    public static String autofillHint(String token) {
        switch (token) {
${hints.join('\n')}
            default: return null;
        }
    }
}
`;
}


// ---- frame contract decoders ----------------------------------------------------------------

const camel = key => key.replace(/[-_]([a-z0-9])/g, (_, c) => c.toUpperCase());

/** Parses a frame type string: `{ base, optional, dims: [n|null...] }`. */
function frameType(ty) {
  let optional = false, dims = [];
  if (ty.endsWith('?')) { optional = true; ty = ty.slice(0, -1); }
  for (let m; (m = ty.match(/\[(\d*)\]$/)); ty = ty.slice(0, m.index)) dims.unshift(m[1] === '' ? null : Number(m[1]));
  return { base: ty, optional, dims };
}

function frameJava(schema) {
  const { types, messages, doc, fieldDocs = {} } = schema.frame;
  const prim = { string: 'String', bool: 'boolean', u8: 'long', u32: 'long', u64: 'long', usize: 'long', i64: 'long', f32: 'float', f64: 'double', any: 'Object' };
  const boxed = { boolean: 'Boolean', long: 'Long', float: 'Float', double: 'Double' };
  const kindOf = base => prim[base] ? 'prim' : types[base]?.enum ? 'enum' : 'object';
  const javaType = ({ base, dims, optional }) => {
    const element = kindOf(base) === 'prim' ? prim[base] : kindOf(base) === 'enum' ? 'String' : base;
    if (dims.length) return element + '[]'.repeat(dims.length);
    return optional && boxed[element] ? boxed[element] : element;
  };
  const unsignedBases = new Set(['u8', 'u32', 'u64', 'usize']);
  const reader = (key, t) => {
    const k = JSON.stringify(key);
    const req = !t.optional;
    const unsigned = unsignedBases.has(t.base);
    if (t.dims.length) {
      const element = kindOf(t.base) === 'prim' ? prim[t.base] : kindOf(t.base) === 'enum' ? 'String' : t.base;
      return `return (${javaType(t)}) GpuFrame.array(GpuFrame.readArray(json, ${k}, ${req}), ${t.dims.length}, ${JSON.stringify(element)}, ${unsigned});`;
    }
    const kind = kindOf(t.base);
    if (kind === 'object') return `JSONObject o = GpuFrame.readObject(json, ${k}, ${req}); return o == null ? null : new ${t.base}(o);`;
    const javaT = kind === 'enum' ? 'String' : prim[t.base];
    if (javaT === 'String') return `return GpuFrame.readString(json, ${k}, ${req});`;
    if (javaT === 'Object') return `return GpuFrame.readAny(json, ${k}, ${req});`;
    if (javaT === 'boolean') return `return GpuFrame.readBoolean(json, ${k}, ${req});`;
    if (javaT === 'long') return `return GpuFrame.readLong(json, ${k}, ${req}, ${unsigned});`;
    if (javaT === 'float') return t.optional
      ? `Double n = GpuFrame.readDouble(json, ${k}, false); return n == null ? null : n.floatValue();`
      : `return GpuFrame.readDouble(json, ${k}, true).floatValue();`;
    return `return GpuFrame.readDouble(json, ${k}, ${req});`;
  };
  const fieldsOf = def => def.tagged
    ? Object.fromEntries([[def.tagged, 'string'], ...Object.values(def.variants).flatMap(fields => Object.entries(fields).map(([k, v]) => [k, v.endsWith('?') ? v : `${v}?`]))])
    : def;
  const requests = new Set(schema.frame.requests ?? []);
  // Builders take what the reader returns, except nested request objects, which their own builders make.
  const paramType = ty => {
    const t = frameType(ty);
    const element = kindOf(t.base) === 'prim' ? prim[t.base] : kindOf(t.base) === 'enum' ? 'String' : 'JSONObject';
    if (t.dims.length) return element + '[]'.repeat(t.dims.length);
    return t.optional && boxed[element] ? boxed[element] : element;
  };
  const builders = (name, def) => Object.entries(def.variants).map(([variant, fields]) => {
    const entries = Object.entries(fields);
    const params = entries.map(([key, ty]) => `${paramType(ty)} ${camel(key)}`);
    const checks = entries.flatMap(([key, ty]) => {
      const t = frameType(ty);
      if (prim[t.base] !== 'long') return [];
      const unsigned = unsignedBases.has(t.base);
      const arg = camel(key), label = JSON.stringify(key);
      if (t.dims.length === 1) return [`GpuFrame.requireSafeLongArray(${arg}, ${label}, ${unsigned}); `];
      if (!t.dims.length) return [`GpuFrame.requireSafeLong(${arg}, ${label}, ${unsigned}); `];
      return [];
    }).join('');
    const pairs = Object.keys(fields).map(key => `, ${JSON.stringify(key)}, ${camel(key)}`).join('');
    return `        /** A \`${variant}\` ${name}. */\n        public static JSONObject ${camel(variant)}(${params.join(', ')}) { ${checks}return GpuFrame.message(${JSON.stringify(def.tagged)}, ${JSON.stringify(variant)}${pairs}); }`;
  });
  const classes = [], constants = [];
  for (const [name, def] of Object.entries(types)) {
    if (def.enum) { constants.push(...def.enum.map(value => `    public static final String ${constant(name)}_${constant(value)} = ${JSON.stringify(value)};`)); continue; }
    if (def.tagged) constants.push(...Object.keys(def.variants).map(value => `    public static final String ${constant(name)}_${constant(value)} = ${JSON.stringify(value)};`));
    const methods = Object.entries(fieldsOf(def)).map(([key, ty]) => {
      const t = frameType(ty);
      const note = fieldDocs[`${name}.${key}`];
      return `        /** \`${key}\`: ${ty}${note ? `. ${note}` : ''} */\n        public ${javaType(t)} ${javaMethod(camel(key))}() { ${reader(key, t)} }`;
    });
    if (requests.has(name)) methods.push(...builders(name, def));
    classes.push(`    public static final class ${name} {
        public final JSONObject json;
        public ${name}(JSONObject json) { this.json = json; }
${methods.join('\n')}
    }`);
  }
  return `${header}package com.lingxia.view.generated;

import org.json.JSONArray;
import org.json.JSONObject;

/**
 * Typed readers over the frame contract (schema.json \`frame\`): ${doc.split(':')[0]}.
 * Messages: ${Object.entries(messages).map(([name, type]) => `${name} = ${type}`).join(', ')}.
 */
public final class GpuFrame {
    private GpuFrame() {}

    /** Largest integer magnitude JSON frame messages carry losslessly across IEEE-754 double and signed 64-bit decoders. */
    public static final long MAX_SAFE_INTEGER = 9007199254740991L;

${constants.join('\n')}

${classes.join('\n\n')}

    /** A request object: the tag, then key/value pairs; arrays become JSON lists, null stays null. */
    static JSONObject message(String tag, String variant, Object... pairs) {
        JSONObject out = new JSONObject();
        try {
            out.put(tag, variant);
            for (int i = 0; i < pairs.length; i += 2) out.put((String) pairs[i], json(pairs[i + 1]));
        } catch (org.json.JSONException impossible) { throw new IllegalArgumentException(impossible); }
        return out;
    }

    private static Object json(Object value) {
        if (value == null) return JSONObject.NULL;
        if (value instanceof Long) return checkSafeLong(((Long) value).longValue(), "value", false);
        if (value instanceof float[]) { JSONArray out = new JSONArray(); for (float v : (float[]) value) { try { out.put((double) v); } catch (org.json.JSONException e) { throw new IllegalArgumentException(e); } } return out; }
        if (value instanceof double[]) { JSONArray out = new JSONArray(); for (double v : (double[]) value) { try { out.put(v); } catch (org.json.JSONException e) { throw new IllegalArgumentException(e); } } return out; }
        if (value instanceof long[]) { JSONArray out = new JSONArray(); for (long v : (long[]) value) out.put(checkSafeLong(v, "item", false)); return out; }
        if (value instanceof boolean[]) { JSONArray out = new JSONArray(); for (boolean v : (boolean[]) value) out.put(v); return out; }
        if (value instanceof Object[]) { JSONArray out = new JSONArray(); for (Object v : (Object[]) value) out.put(json(v)); return out; }
        return value;
    }

    static void requireSafeLong(Long value, String label, boolean unsigned) {
        if (value != null) checkSafeLong(value.longValue(), label, unsigned);
    }

    static void requireSafeLongArray(long[] values, String label, boolean unsigned) {
        if (values == null) return;
        for (int i = 0; i < values.length; i++) checkSafeLong(values[i], label + "[" + i + "]", unsigned);
    }

    private static long checkSafeLong(long value, String label, boolean unsigned) {
        if (unsigned) {
            if (value < 0L || value > MAX_SAFE_INTEGER)
                throw new IllegalArgumentException("integer '" + label + "' out of [0, " + MAX_SAFE_INTEGER + "] safe range");
        } else if (value < -MAX_SAFE_INTEGER || value > MAX_SAFE_INTEGER) {
            throw new IllegalArgumentException("integer '" + label + "' out of [-" + MAX_SAFE_INTEGER + ", " + MAX_SAFE_INTEGER + "] safe range");
        }
        return value;
    }

    static JSONArray readArray(JSONObject json, String key, boolean required) {
        JSONArray list = json.optJSONArray(key);
        if (list == null && required) throw new IllegalArgumentException("missing array '" + key + "'");
        return list;
    }

    static JSONObject readObject(JSONObject json, String key, boolean required) {
        JSONObject o = json.optJSONObject(key);
        if (o == null && required) throw new IllegalArgumentException("missing object '" + key + "'");
        return o;
    }

    static String readString(JSONObject json, String key, boolean required) {
        Object v = json.opt(key);
        if (v == null || v == JSONObject.NULL) {
            if (required) throw new IllegalArgumentException("missing string '" + key + "'");
            return null;
        }
        if (v instanceof String) return (String) v;
        throw new IllegalArgumentException("expected string '" + key + "'");
    }

    static Object readAny(JSONObject json, String key, boolean required) {
        Object v = json.opt(key);
        if (v == null) {
            if (required) throw new IllegalArgumentException("missing '" + key + "'");
            return null;
        }
        return v == JSONObject.NULL ? null : v;
    }

    static Boolean readBoolean(JSONObject json, String key, boolean required) {
        Object v = json.opt(key);
        if (v == null || v == JSONObject.NULL) {
            if (required) throw new IllegalArgumentException("missing boolean '" + key + "'");
            return null;
        }
        if (v instanceof Boolean) return (Boolean) v;
        throw new IllegalArgumentException("expected boolean '" + key + "'");
    }

    static Double readDouble(JSONObject json, String key, boolean required) {
        Object v = json.opt(key);
        if (v == null || v == JSONObject.NULL) {
            if (required) throw new IllegalArgumentException("missing number '" + key + "'");
            return null;
        }
        if (v instanceof Number) return ((Number) v).doubleValue();
        throw new IllegalArgumentException("expected number '" + key + "'");
    }

    static Long readLong(JSONObject json, String key, boolean required, boolean unsigned) {
        Object v = json.opt(key);
        if (v == null || v == JSONObject.NULL) {
            if (required) throw new IllegalArgumentException("missing integer '" + key + "'");
            return null;
        }
        return parseLongValue(v, key, unsigned);
    }

    private static long parseLongValue(Object v, String label, boolean unsigned) {
        if (v instanceof Long || v instanceof Integer || v instanceof Short || v instanceof Byte)
            return checkSafeLong(((Number) v).longValue(), label, unsigned);
        if (v instanceof Double || v instanceof Float) {
            double d = ((Number) v).doubleValue();
            if (!Double.isFinite(d) || d != Math.rint(d) || (unsigned ? d < 0.0 : d < -MAX_SAFE_INTEGER) || d > MAX_SAFE_INTEGER)
                throw new IllegalArgumentException("expected safe integer '" + label + "': " + v);
            return (long) d;
        }
        String s = v.toString();
        try {
            long parsed = unsigned ? Long.parseUnsignedLong(s) : Long.parseLong(s);
            return checkSafeLong(parsed, label, unsigned);
        } catch (NumberFormatException e) {
            throw new IllegalArgumentException("expected integer '" + label + "': " + s, e);
        }
    }

    /** A JSON list as a Java array of \`element\` (nested \`depth\` deep); null when absent. */
    static Object array(JSONArray list, int depth, String element, boolean unsigned) {
        if (list == null) return null;
        int n = list.length();
        if (depth > 1) {
            Object[] out = (Object[]) java.lang.reflect.Array.newInstance(arrayClass(element, depth - 1), n);
            for (int i = 0; i < n; i++) out[i] = array(list.optJSONArray(i), depth - 1, element, unsigned);
            return out;
        }
        switch (element) {
            case "float": { float[] out = new float[n]; for (int i = 0; i < n; i++) out[i] = (float) list.optDouble(i); return out; }
            case "double": { double[] out = new double[n]; for (int i = 0; i < n; i++) out[i] = list.optDouble(i); return out; }
            case "long": { long[] out = new long[n]; for (int i = 0; i < n; i++) out[i] = parseLongValue(list.opt(i), "item[" + i + "]", unsigned); return out; }
            case "boolean": { boolean[] out = new boolean[n]; for (int i = 0; i < n; i++) out[i] = list.optBoolean(i); return out; }
            case "String": { String[] out = new String[n]; for (int i = 0; i < n; i++) out[i] = list.isNull(i) ? null : list.optString(i); return out; }
            case "Object": { Object[] out = new Object[n]; for (int i = 0; i < n; i++) out[i] = list.opt(i); return out; }
            default: {
                Object[] out = (Object[]) java.lang.reflect.Array.newInstance(arrayClass(element, 0), n);
                for (int i = 0; i < n; i++) out[i] = wrap(element, list.optJSONObject(i));
                return out;
            }
        }
    }

    private static Class<?> arrayClass(String element, int depth) {
        Class<?> base;
        switch (element) {
            case "float": base = float.class; break;
            case "double": base = double.class; break;
            case "long": base = long.class; break;
            case "boolean": base = boolean.class; break;
            case "String": base = String.class; break;
            case "Object": base = Object.class; break;
            default: base = typeClass(element);
        }
        for (int i = 0; i < depth; i++) base = java.lang.reflect.Array.newInstance(base, 0).getClass();
        return base;
    }

    private static Class<?> typeClass(String name) {
        switch (name) {
${Object.entries(types).filter(([, def]) => !def.enum).map(([name]) => `            case ${JSON.stringify(name)}: return ${name}.class;`).join('\n')}
            default: throw new IllegalArgumentException(name);
        }
    }

    private static Object wrap(String name, JSONObject json) {
        if (json == null) return null;
        switch (name) {
${Object.entries(types).filter(([, def]) => !def.enum).map(([name]) => `            case ${JSON.stringify(name)}: return new ${name}(json);`).join('\n')}
            default: throw new IllegalArgumentException(name);
        }
    }
}
`;
}

function frameSwift(schema) {
  const { types, messages, fieldDocs = {} } = schema.frame;
  const prim = { string: 'String', bool: 'Bool', u8: 'UInt8', u32: 'UInt32', u64: 'UInt64', usize: 'UInt64', i64: 'Int64', f32: 'Float', f64: 'Double', any: 'GpuJSON' };
  const swiftType = ty => {
    const t = frameType(ty);
    let element = prim[t.base] ?? (types[t.base]?.enum ? 'String' : `GpuFrame${t.base}`);
    for (const _ of t.dims) element = `[${element}]`;
    return t.optional ? `${element}?` : element;
  };
  const fieldsOf = def => def.tagged
    ? Object.fromEntries([[def.tagged, 'string'], ...Object.values(def.variants).flatMap(fields => Object.entries(fields).map(([k, v]) => [k, v.endsWith('?') ? v : `${v}?`]))])
    : def;
  // A struct the platform sends (inside a request, or named in `encodes`) encodes as well.
  const encodable = new Set();
  const reach = name => {
    const def = types[name];
    if (!def || def.enum) return;
    for (const ty of def.tagged ? Object.values(def.variants).flatMap(Object.values) : Object.values(def)) {
      const base = frameType(ty).base;
      if (types[base] && !types[base].enum && !types[base].tagged && !encodable.has(base)) { encodable.add(base); reach(base); }
    }
  };
  for (const name of [...(schema.frame.requests ?? []), ...(schema.frame.encodes ?? [])]) {
    if (!types[name].tagged) encodable.add(name);
    reach(name);
  }
  const structs = Object.entries(types).filter(([, def]) => !def.enum).map(([name, def]) => {
    const fields = Object.entries(fieldsOf(def));
    const props = fields.map(([key, ty]) => `${fieldDocs[`${name}.${key}`] ? `    /// ${fieldDocs[`${name}.${key}`]}\n` : ''}    public let ${camel(key)}: ${swiftType(ty)}`);
    const keys = fields.map(([key]) => `        case ${camel(key)} = ${JSON.stringify(key)}`);
    return `/// \`${name}\` in the frame contract.
public struct GpuFrame${name}: ${encodable.has(name) ? 'Codable' : 'Decodable'}, Sendable {
${props.join('\n')}

    enum CodingKeys: String, CodingKey {
${keys.join('\n')}
    }
}`;
  });
  const requests = new Set(schema.frame.requests ?? []);
  const messageType = ty => {
    const t = frameType(ty);
    let element = prim[t.base] ?? (types[t.base]?.enum ? 'String' : requests.has(t.base) ? `GpuFrame${t.base}Message` : `GpuFrame${t.base}`);
    for (const _ of t.dims) element = `[${element}]`;
    return t.optional ? `${element}?` : element;
  };
  const swiftSafeCheck = (key, ty) => {
    const t = frameType(ty), arg = camel(key), desc = JSON.stringify(`${key} exceeds IEEE-754 safe integer range`);
    const unsigned64 = t.base === 'u64' || t.base === 'usize';
    const signed64 = t.base === 'i64';
    if (!unsigned64 && !signed64) return [];
    if (!t.dims.length && !t.optional) {
      const cond = unsigned64 ? `${arg} <= GpuFrameInputLimits.maxSafeInteger` : `${arg} >= GpuFrameInputLimits.minSafeInteger && ${arg} <= Int64(GpuFrameInputLimits.maxSafeInteger)`;
      return [`            guard ${cond} else { throw EncodingError.invalidValue(${arg}, EncodingError.Context(codingPath: encoder.codingPath, debugDescription: ${desc})) }`];
    }
    if (!t.dims.length && t.optional) {
      const bad = unsigned64 ? `v > GpuFrameInputLimits.maxSafeInteger` : `(v < GpuFrameInputLimits.minSafeInteger || v > Int64(GpuFrameInputLimits.maxSafeInteger))`;
      return [`            if let v = ${arg}, ${bad} { throw EncodingError.invalidValue(v, EncodingError.Context(codingPath: encoder.codingPath, debugDescription: ${desc})) }`];
    }
    if (t.dims.length === 1 && !t.optional) {
      const bad = unsigned64 ? `$0 > GpuFrameInputLimits.maxSafeInteger` : `($0 < GpuFrameInputLimits.minSafeInteger || $0 > Int64(GpuFrameInputLimits.maxSafeInteger))`;
      return [`            if let v = ${arg}.first(where: { ${bad} }) { throw EncodingError.invalidValue(v, EncodingError.Context(codingPath: encoder.codingPath, debugDescription: ${desc})) }`];
    }
    return [];
  };
  const messages_ = [...requests].map(name => {
    const def = types[name];
    const cases = Object.entries(def.variants).map(([variant, fields]) => {
      const params = Object.entries(fields).map(([key, ty]) => `${camel(key)}: ${messageType(ty)}`);
      return `    case ${camel(variant)}${params.length ? `(${params.join(', ')})` : ''}`;
    });
    const encodes = Object.entries(def.variants).map(([variant, fields]) => {
      const entries = Object.entries(fields);
      const keys = Object.keys(fields);
      const bind = keys.length ? `(${keys.map(key => `let ${camel(key)}`).join(', ')})` : '';
      const checks = entries.flatMap(([key, ty]) => swiftSafeCheck(key, ty));
      const lines = [...checks, ...keys.map(key => `            try container.encode(${camel(key)}, forKey: GpuFrameKey(${JSON.stringify(key)}))`)];
      return `        case .${camel(variant)}${bind}:\n            try container.encode(${JSON.stringify(variant)}, forKey: GpuFrameKey(${JSON.stringify(def.tagged)}))${lines.length ? '\n' + lines.join('\n') : ''}`;
    });
    return `/// A \`${name}\` the platform sends to the core.
public enum GpuFrame${name}Message: Encodable, Sendable {
${cases.join('\n')}

    public func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: GpuFrameKey.self)
        switch self {
${encodes.join('\n')}
        }
    }
}`;
  });
  const enums = Object.entries(types).filter(([, def]) => def.enum).map(([name, def]) =>
    `/// \`${name}\` values.\npublic enum GpuFrame${name}: String, Sendable {\n${def.enum.map(value => `    case ${camel(value)} = ${JSON.stringify(value)}`).join('\n')}\n}`);
  return `// Generated from contracts/view/schema.json; do not edit.
// The frame contract every Apple platform decodes: ${Object.entries(messages).map(([name, type]) => `${name} = ${type}`).join(', ')}.
import Foundation

/// Any JSON value, for contract fields typed \`any\`.
public enum GpuJSON: Codable, Sendable, Equatable {
    case null
    case bool(Bool)
    case number(Double)
    case string(String)
    case array([GpuJSON])
    case object([String: GpuJSON])

    public init(from decoder: Decoder) throws {
        let container = try decoder.singleValueContainer()
        if container.decodeNil() { self = .null }
        else if let value = try? container.decode(Bool.self) { self = .bool(value) }
        else if let value = try? container.decode(Double.self) { self = .number(value) }
        else if let value = try? container.decode(String.self) { self = .string(value) }
        else if let value = try? container.decode([GpuJSON].self) { self = .array(value) }
        else { self = .object(try container.decode([String: GpuJSON].self)) }
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.singleValueContainer()
        switch self {
        case .null: try container.encodeNil()
        case .bool(let value): try container.encode(value)
        case .number(let value): try container.encode(value)
        case .string(let value): try container.encode(value)
        case .array(let value): try container.encode(value)
        case .object(let value): try container.encode(value)
        }
    }
}

${enums.join('\n\n')}

${structs.join('\n\n')}

/// The core's editor limits and JSON frame safe-integer bounds; an input mirror holds itself to them, since a rejected edit fails the session.
public enum GpuFrameInputLimits {
    public static let maxSafeInteger: UInt64 = 9_007_199_254_740_991
    public static let minSafeInteger: Int64 = -9_007_199_254_740_991
${['editorTextBytes', 'inputRequestBytes', 'inputBatchEdits', 'clipboardItems', 'pasteHtmlBytes', 'pasteRequestBytes', 'transferFiles'].map(name => `    public static let ${name} = ${schema.limits[name]}`).join('\n')}
}

/// A JSON key named at run time, for request encoders.
public struct GpuFrameKey: CodingKey {
    public let stringValue: String
    public var intValue: Int? { nil }
    public init(_ string: String) { stringValue = string }
    public init?(stringValue: String) { self.stringValue = stringValue }
    public init?(intValue: Int) { nil }
}

${messages_.join('\n\n')}
`;
}

/**
 * The default pack as lingxia-theme resolves it in each look, accent family included; a Rust test records palette.json.
 * A palette recorded before a role was added or removed yields `{ stale }` instead of outputs: the role code must be
 * generated before lingxia-theme can compile and record it.
 */
async function palette(schema) {
  const resolved = JSON.parse(await readFile(join(contractsRoot, 'palette.json'), 'utf8'));
  const roles = schema.roles.map(role => role.name);
  const looks = ['light', 'dark', 'high-contrast-light', 'high-contrast-dark'];
  const differ = looks.filter(appearance => Object.keys(resolved[appearance] ?? {}).join() !== roles.join());
  if (differ.length)
    return { stale: `contracts/view/palette.json: ${differ.join(', ')} roles differ from schema.json; record with LINGXIA_UPDATE_PALETTE=1 cargo test -p lingxia-theme, then generate again` };
  // Neither a host's role nor a chart color as text is a slot a page could ask for.
  const hidden = new Set(schema.roles.filter(role => role.scope === 'host' || role.internal && textOf(role, roles)).map(role => role.name));
  const slots = look => Object.fromEntries(Object.entries(resolved[look]).filter(([name]) => !hidden.has(name)));
  const head = '// Generated from contracts/view/palette.json; do not edit.\n';
  const js = `${head}/** The default theme resolved per look, high contrast included, derived roles too: role → #rrggbbaa. */
export const defaultPalette = Object.freeze({
${looks.map(look => `  ${JSON.stringify(look)}: Object.freeze(${JSON.stringify(slots(look))}),`).join('\n')}
});
`;
  const internal = schema.roles.filter(role => role.internal && !hidden.has(role.name)).map(role => JSON.stringify(role.name));
  const dts = `${head}import type { ColorRole } from './authoring.js';
/** A palette slot: a role, or a line pair a lifted surface draws its contents with. */
export type PaletteSlot = ColorRole | ${internal.join(' | ')};
/** The default theme resolved per look, high contrast included, derived roles too: slot → #rrggbbaa. */
export declare const defaultPalette: { readonly [look in ${looks.map(look => JSON.stringify(look)).join(' | ')}]: Readonly<Record<PaletteSlot, string>> };
`;
  return { outputs: { 'packages/lingxia-view/src/generated/palette.js': js, 'packages/lingxia-view/src/generated/palette.d.ts': dts } };
}

/** Why the palette outputs were left out of the last generation, if they were. */
export let stalePalette;

const WEBVIEW_CANVAS_TYPES = [
  'ColorRole', 'AppColor', 'NamedColor', 'SystemColor', 'Color',
  'CanvasMatrix', 'CanvasGradient', 'CanvasPattern', 'ImageData', 'CanvasImageOptions',
  'CanvasImageSource', 'LibOffscreenCanvas', 'CanvasPathMethods', 'Path2D', 'TextMetrics', 'CanvasCompositeOperation',
  'CanvasContext', 'CanvasSize', 'CanvasFrame',
];
const WEBVIEW_STDLIB_TYPES = new Set(['Partial', 'Readonly', 'ReadonlyArray', 'Record', 'ArrayLike', 'Uint8ClampedArray', 'ImageBitmap', 'OffscreenCanvas']);

/** Exact named declarations from `authoring`, with doc comments and closed type-reference verification. */
function namedDeclarations(authoring, names) {
  const file = ts.createSourceFile('authoring.d.ts', authoring, ts.ScriptTarget.Latest, true);
  const byName = new Map();
  for (const statement of file.statements) {
    if (statement.name?.text) byName.set(statement.name.text, statement);
  }
  const allowed = new Set([...names, ...WEBVIEW_STDLIB_TYPES]);
  const chunks = [];
  for (const name of names) {
    const node = byName.get(name);
    if (!node) throw new Error(`authoring.d.ts lost ${name}`);
    // A conditional type's `infer X` binds X for its true branch, which the walk reaches later.
    const inferred = new Set();
    const checkRefs = cur => {
      if (ts.isInferTypeNode(cur)) inferred.add(cur.typeParameter.name.text);
      if (ts.isTypeReferenceNode(cur) && ts.isIdentifier(cur.typeName)) {
        const ref = cur.typeName.text;
        if (!allowed.has(ref) && !inferred.has(ref)) throw new Error(`webview canvas.ts: ${name} references ${ref}, which is not in WEBVIEW_CANVAS_TYPES`);
      }
      ts.forEachChild(cur, checkRefs);
    };
    checkRefs(node);
    chunks.push(authoring.slice(node.getFullStart(), node.end).replace(/^\s*\n/, ''));
  }
  return `${chunks.join('\n')}\n`;
}

/**
 * What a WebView page needs to share canvas draw functions and role names with the View: the
 * context types verbatim, the role tables, and the Tailwind preset over `--lx-<role>`.
 */
function webview(schema, authoring) {
  const roles = pageRoles(schema).map(role => role.name);
  const types = `${header}// The View's canvas and color types, so a draw function typed against either runs in both.
${namedDeclarations(authoring, WEBVIEW_CANVAS_TYPES)}`;
  const tables = `${header}export const roles: ReadonlySet<string> = new Set(${JSON.stringify(roles)});
/** CSS system colors, lower-cased, to the role each paints as. */
export const systemColors: Readonly<Record<string, string>> = ${JSON.stringify(systemColors)};
`;
  // The View draws a line on an overlay in its pair by itself; a web page has to name it.
  const css = `/* Generated from contracts/view/schema.json; do not edit. */
/* The View's color roles as Tailwind colors over the host's \`--lx-<role>\` variables: \`text-muted\` is \`muted\`, as in the View. */
@theme inline {
${[...roles, 'line-on-overlay'].map(role => `  --color-${role.replace(/^text-/, '')}: var(--lx-${role});`).join('\n')}
}
`;
  return {
    'packages/lingxia-webview/src/generated/canvas.ts': types,
    'packages/lingxia-webview/src/generated/roles.ts': tables,
    'packages/lingxia-webview/tailwind.css': css,
  };
}

/** Map of repository-relative path to generated content. */
export async function generate(schema) {
  validate(schema);
  validateAuthor(schema);
  const api = (await readFile(join(contractsRoot, 'api.d.ts'), 'utf8')).replace(/\r\n/g, '\n');
  const generated = {
    'crates/lingxia-view/src/protocol/generated.rs': rust(schema),
    'crates/lingxia-theme/src/generated.rs': themeRust(schema),
    'packages/lingxia-view/schemas/theme.schema.json': themeSchema(schema),
    'crates/lingxia-lxapp/src/page/view_limits.rs': lxappLimits(schema),
    'packages/lingxia-view/src/generated/wire.js': wire(schema),
    'packages/lingxia-view/src/generated/testing.js': testingFields(schema),
    'packages/lingxia-view/src/generated/contract.js': contract(schema, commonProps(api)),
    'packages/lingxia-view/src/generated/authoring.d.ts': authoring(schema, api),
    'lingxia-sdk/android/lingxia/src/main/java/com/lingxia/view/generated/GpuSemantics.java': androidSemantics(schema),
    'lingxia-sdk/android/lingxia/src/main/java/com/lingxia/view/generated/GpuInput.java': androidInput(schema),
    'lingxia-sdk/android/lingxia/src/main/java/com/lingxia/view/generated/GpuFrame.java': frameJava(schema),
    'lingxia-sdk/apple/Sources/Platform/View/GpuFrame.swift': frameSwift(schema),
    'lingxia-sdk/apple/Sources/Platform/View/GpuSemantics.swift': swiftSemantics(schema),
  };
  Object.assign(generated, webview(schema, generated['packages/lingxia-view/src/generated/authoring.d.ts']));
  Object.assign(generated, (await import('./arkts.mjs')).arkts(schema));
  const resolved = await palette(schema);
  stalePalette = resolved.stale;
  Object.assign(generated, resolved.outputs ?? {});
  Object.assign(generated, await webgpuStream());
  generated['crates/lingxia-view/src/webgpu/cases.js'] = await webgpuCases(generated);
  generated['crates/lingxia-view/src/session/tests/runtime.js'] = await nativeTestRuntime(generated);
  Object.assign(generated, await docs(schema, generated));
  return generated;
}

/** Paths whose committed content differs from a fresh generation. */
export async function drift(schema, root = repositoryRoot) {
  const stale = [];
  for (const [path, content] of Object.entries(await generate(schema))) {
    const current = await readFile(join(root, path), 'utf8').catch(() => null);
    if (current?.replace(/\r\n/g, '\n') !== content) stale.push(path);
  }
  if (stalePalette) stale.push(stalePalette);
  return stale;
}

// Not top-level await: docs.mjs imports this module back, and would wait on its evaluation.
const main = async () => {
  const schema = await readSchema();
  if (process.argv.includes('--check')) {
    const stale = await drift(schema);
    if (stale.length) {
      console.error(`Generated contract artifacts are stale; run node ${relative(process.cwd(), fileURLToPath(import.meta.url))}:\n  ${stale.join('\n  ')}`);
      process.exit(1);
    }
  } else {
    // Unchanged outputs keep their bytes and mtime: platform builds watch some of them.
    for (const [path, content] of Object.entries(await generate(schema))) {
      const target = join(repositoryRoot, path);
      if ((await readFile(target, 'utf8').catch(() => undefined))?.replace(/\r\n/g, '\n') === content) continue;
      await mkdir(dirname(target), { recursive: true });
      await writeFile(target, content);
      console.log(`wrote ${path}`);
    }
    if (stalePalette) console.warn(`skipped packages/lingxia-view/src/generated/palette.{js,d.ts}: ${stalePalette}`);
  }
};
if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1])
  main().catch(error => { console.error(error); process.exit(1); });
