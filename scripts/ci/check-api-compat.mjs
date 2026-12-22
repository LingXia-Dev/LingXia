#!/usr/bin/env node
// Fail a breaking change to the Logic API that no commit marks with `!`.
//
// The baseline is `api.json` at the newest `lingxia-logic-v*` release tag. What an lxapp (`app`)
// or the Control app (`control`) reaches is gated; `@lingxia/logic/internal/*` is no promise.
// A break already present at the merge base belongs to the change that made it, so only what
// this range adds needs its own `!`.
//
// Text is all the gate has, so it judges types by their spelled-out unions: a call may take more
// (`'a'` → `'a' | 'b'` in a parameter), a result may give more or less of a union, and any other
// change to a type's text is breaking.
import { execFileSync } from 'node:child_process';
import process from 'node:process';
import { audienceOf } from '../../packages/lingxia-logic/scripts/audience.mjs';
import { readCommits } from '../release/changelog.mjs';
import { mergeBase } from './check-release-notes.mjs';

export const API_JSON = 'packages/lingxia-logic/api.json';
const RELEASE_TAGS = 'lingxia-logic-v*';

const squash = (text) => String(text ?? '').replace(/\s+/g, ' ').trim();

/** The parts of a type's top-level union, so `'a' | Promise<'b' | 'c'>` is two parts. */
export function unionParts(text) {
  const parts = [];
  let depth = 0;
  let quote = null;
  let part = '';
  const source = squash(text);
  for (let i = 0; i < source.length; i++) {
    const c = source[i];
    if (quote) {
      if (c === quote && source[i - 1] !== '\\') quote = null;
    } else if (c === '"' || c === "'" || c === '`') {
      quote = c;
    } else if ('([{<'.includes(c)) {
      depth++;
    } else if (')]}'.includes(c) || (c === '>' && source[i - 1] !== '=')) {
      depth--;
    } else if (c === '|' && depth === 0) {
      if (part.trim()) parts.push(part.trim());
      part = '';
      continue;
    }
    part += c;
  }
  if (part.trim()) parts.push(part.trim());
  return new Set(parts);
}

const within = (small, large) => [...small].every((part) => large.has(part));

/**
 * Whether code written against `before` still compiles against `after`. A value the caller
 * passes (`in`) may only widen; one it reads (`out`) may widen or narrow its union; one that
 * goes both ways (`both`) may only widen.
 */
export function compatible(before, after, direction) {
  if (squash(before) === squash(after)) return true;
  const old = unionParts(before);
  const next = unionParts(after);
  if (direction === 'out') return within(old, next) || within(next, old);
  return within(old, next);
}

function gateAudience(member) {
  if (String(member.entry ?? '').includes('/internal/')) return 'internal';
  return audienceOf(member.path) === 'any' ? 'app' : 'control';
}

/** Each named type's audience and direction, from the members that reach it. */
function typeRoles(api) {
  const names = api.types.map((type) => type.name).filter((name) => /^\w+$/.test(name));
  const pattern = names.length
    ? new RegExp(`\\b(${names.sort((a, b) => b.length - a.length).join('|')})\\b`, 'g')
    : null;
  const named = (text) => (pattern ? [...String(text ?? '').matchAll(pattern)].map(([name]) => name) : []);
  // A parameter's own names go in; those in a callback's parameter list come back out.
  const parameterNames = (text) => {
    const source = String(text ?? '');
    const back = [];
    let rest = source;
    for (const match of source.matchAll(/\(([^()]*)\)\s*=>/g)) {
      back.push(...named(match[1]));
      rest = rest.replace(match[0], '=>');
    }
    return { in: named(rest), out: back };
  };
  const byName = new Map(api.types.map((type) => [type.name, type]));
  const roles = new Map();
  const visit = (name, audience, direction) => {
    const role = roles.get(name) ?? { audiences: new Set(), directions: new Set() };
    roles.set(name, role);
    if (role.audiences.has(audience) && (!direction || role.directions.has(direction))) return;
    role.audiences.add(audience);
    if (direction) role.directions.add(direction);
    const type = byName.get(name);
    if (!type) return;
    for (const next of named([type.text, ...type.fields.map((field) => field.type)].join('\n'))) {
      visit(next, audience, direction);
    }
  };
  for (const member of api.members) {
    const audience = gateAudience(member);
    for (const signature of member.signatures) {
      for (const parameter of signature.parameters) {
        const names = parameterNames(parameter.type);
        for (const name of names.in) visit(name, audience, 'in');
        for (const name of names.out) visit(name, audience, 'out');
      }
      for (const name of named(signature.returns)) visit(name, audience, 'out');
    }
    for (const name of named(member.type)) visit(name, audience, 'out');
    // An inline option or result type is filed under its member: `lx.ui.alert(options)`.
    for (const type of api.types) if (type.name.startsWith(`${member.path}(`)) visit(type.name, audience, 'both');
  }
  // An export says who can name a type, not which way its values go.
  for (const [entry, exported] of Object.entries(api.exports ?? {})) {
    const audience = entry.includes('/internal/') ? 'internal' : 'app';
    for (const name of exported) visit(name, audience, null);
  }
  return roles;
}

function roleOf(roles, name) {
  const role = roles.get(name);
  if (!role) return { audience: 'internal', direction: 'out' };
  const audience = role.audiences.has('app') ? 'app' : role.audiences.has('control') ? 'control' : 'internal';
  // No call takes a type only exported, so it is read, never passed in.
  const direction = role.directions.size === 0 ? 'out' : role.directions.size === 1 ? [...role.directions][0] : 'both';
  return { audience, direction };
}

/** Whether a call written for `before` still compiles against `after`. */
function signatureKept(before, after) {
  if (!compatible(before.returns, after.returns, 'out')) return false;
  const count = Math.max(before.parameters.length, after.parameters.length);
  for (let i = 0; i < count; i++) {
    const old = before.parameters[i];
    const next = after.parameters[i];
    if (!next) return false;
    if (!old) {
      if (next.required) return false;
      continue;
    }
    if (next.required && !old.required) return false;
    if (!compatible(old.type, next.type, 'in')) return false;
  }
  return true;
}

function brief(text) {
  const flat = squash(text);
  return flat.length > 80 ? `${flat.slice(0, 77)}...` : flat;
}

/** `before → after`, each cut to where they first differ when long. */
function change(before, after) {
  const a = squash(before);
  const b = squash(after);
  let at = 0;
  while (at < a.length && a[at] === b[at]) at++;
  const cut = (text) => {
    const start = Math.max(0, at - 20);
    const piece = text.slice(start, start + 60);
    return `${start > 0 ? '...' : ''}${piece}${start + 60 < text.length ? '...' : ''}`;
  };
  return `${cut(a)} → ${cut(b)}`;
}

/** What `current` breaks of `baseline`, each `{ audience, change }`, internal ones left out. */
export function breakingChanges(baseline, current) {
  const changes = [];
  const add = (audience, change) => {
    if (audience !== 'internal') changes.push({ audience, change });
  };

  const members = new Map(current.members.map((member) => [member.path, member]));
  for (const old of baseline.members) {
    const audience = gateAudience(old);
    const next = members.get(old.path);
    if (!next) {
      add(audience, `${old.path}: removed`);
      continue;
    }
    if (next.kind !== old.kind) add(audience, `${old.path}: a ${old.kind}, now a ${next.kind}`);
    if (old.type !== undefined && !compatible(old.type, next.type ?? '', 'out')) {
      add(audience, `${old.path}: ${change(old.type, next.type)}`);
    }
    for (const signature of old.signatures) {
      if (!next.signatures.some((candidate) => signatureKept(signature, candidate))) {
        add(audience, `${old.path}: no call matches \`${brief(signature.text)}\``);
      }
    }
  }

  const roles = typeRoles(baseline);
  const types = new Map(current.types.map((type) => [type.name, type]));
  for (const old of baseline.types) {
    const { audience, direction } = roleOf(roles, old.name);
    const next = types.get(old.name);
    if (!next) {
      add(audience, `${old.name}: removed`);
      continue;
    }
    if ((old.text !== undefined || next.text !== undefined) && !compatible(old.text ?? '', next.text ?? '', direction)) {
      add(audience, `${old.name}: ${change(old.text ?? '{…}', next.text ?? '{…}')}`);
    }
    const fields = new Map(next.fields.map((field) => [field.name, field]));
    for (const field of old.fields) {
      const now = fields.get(field.name);
      if (!now) {
        add(audience, `${old.name}.${field.name}: removed`);
        continue;
      }
      if (!compatible(field.type, now.type, direction)) {
        add(audience, `${old.name}.${field.name}: ${change(field.type, now.type)}`);
      }
      if (direction !== 'out' && now.required && !field.required) add(audience, `${old.name}.${field.name}: now required`);
      if (direction !== 'in' && field.required && !now.required) add(audience, `${old.name}.${field.name}: now optional`);
    }
    if (direction !== 'out') {
      const known = new Set(old.fields.map((field) => field.name));
      for (const field of next.fields) {
        if (field.required && !known.has(field.name)) add(audience, `${old.name}.${field.name}: added as required`);
      }
    }
  }

  for (const [entry, exported] of Object.entries(baseline.exports ?? {})) {
    if (entry.includes('/internal/')) continue;
    const now = new Set(current.exports?.[entry] ?? []);
    for (const name of exported) {
      if (!now.has(name)) add(roleOf(roles, name).audience === 'control' ? 'control' : 'app', `${entry} no longer exports ${name}`);
    }
  }
  return changes;
}

function git(args) {
  return execFileSync('git', args, { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024, stdio: ['ignore', 'pipe', 'pipe'] });
}

/** The api.json `ref` has, or null before the file existed. */
function apiAt(ref) {
  try {
    return JSON.parse(git(['show', `${ref}:${API_JSON}`]));
  } catch (error) {
    if (/exists on disk, but not in|does not exist in/.test(String(error.stderr))) return null;
    throw error;
  }
}

export function lastRelease() {
  return git(['tag', '--list', '--sort=-v:refname', RELEASE_TAGS]).split('\n').find((tag) => tag.trim())?.trim() ?? null;
}

function main(argv) {
  const base = argv[0] ?? null;
  const head = argv[1] ?? 'HEAD';
  const release = lastRelease();
  if (!release) {
    process.stderr.write(`No ${RELEASE_TAGS} tag to compare with; fetch the tags: git fetch --tags origin\n`);
    return 2;
  }
  const baseline = apiAt(release);
  const current = apiAt(head);
  if (!baseline) {
    process.stdout.write(`api compat: ${release} published no ${API_JSON}, so there is nothing to compare with\n`);
    return 0;
  }
  if (baseline.schema !== current.schema) {
    process.stderr.write(`${release} has api.json schema ${baseline.schema}, ${head} has ${current.schema}; compare them by hand.\n`);
    return 2;
  }

  let range = `${release}..${head}`;
  let earlier = new Set();
  if (base) {
    const shared = mergeBase(base, head);
    if (!shared) {
      process.stderr.write(`Cannot find a commit shared by ${base} and ${head}; deepen the clone.\n`);
      return 2;
    }
    range = `${shared}..${head}`;
    const before = apiAt(shared);
    if (before) earlier = new Set(breakingChanges(baseline, before).map(({ audience, change }) => `${audience} ${change}`));
  }
  const added = breakingChanges(baseline, current).filter(({ audience, change }) => !earlier.has(`${audience} ${change}`));
  if (added.length === 0) {
    process.stdout.write(`api compat: nothing breaks the Logic API of ${release}\n`);
    return 0;
  }

  const lines = [];
  for (const audience of ['app', 'control']) {
    const own = added.filter((entry) => entry.audience === audience);
    if (own.length) lines.push(`${audience === 'app' ? 'Every lxapp' : 'The Control app'}:`, ...own.map(({ change }) => `  ${change}`));
  }
  const marked = readCommits(range).filter((commit) => commit.breaking);
  if (marked.length > 0) {
    process.stdout.write(
      [`api compat: ${added.length} breaking change(s) to the Logic API of ${release}, marked by`, ...marked.map((commit) => `  ${commit.hash.slice(0, 9)} ${commit.subject}`), ...lines, ''].join('\n'),
    );
    return 0;
  }
  process.stderr.write(
    [
      `This change breaks the Logic API of ${release}, and no commit in ${range} says so.`,
      ...lines,
      '',
      'Mark the commit that makes the break with `!` (`refactor(logic)!: …`), or keep the old shape.',
      '',
    ].join('\n'),
  );
  return 1;
}

if (import.meta.url === `file://${process.argv[1]}`) process.exit(main(process.argv.slice(2)));
export { main };
