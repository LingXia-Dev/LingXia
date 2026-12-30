import { readFileSync } from 'node:fs';

const json = path => JSON.parse(readFileSync(new URL('../../../../../' + path, import.meta.url)));
export const logic = json('packages/lingxia-logic/api.json').members
  .filter(m => m.entry === 'global' && m.path.startsWith('lx.') && m.kind !== 'namespace')
  .map(m => m.path).sort();
export const view = Object.entries(json('contracts/view/schema.json').elements)
  .filter(([name, element]) => element.binding || ['button', 'link'].includes(name)
    || (element.style ?? []).some(group => group === 'scroll' || group === 'overscroll'))
  .map(([name]) => 'view:' + name).sort();

export function acted(c) {
  const action = /^(page\.(click|dblclick|fill|type|press|selectOption)|gesture\.|finger\.|chrome\.tap|device\.turn)/;
  return Boolean(c.gestures?.length || c.steps?.some(s => action.test(s.name) || acted(s)));
}

export const behavioral = id => !/^(ARGS|SHAPE|PEND)-/.test(id);

// A recorder sees property reads too. Report reach separately from assertions.
export function evidence(cases) {
  const reached = new Set();
  for (const c of cases) {
    if (c.app_id !== 'lingxia-showcase' || c.status !== 'passed' || c.flaky || c.attempts?.length > 1
        || !behavioral(c.id)) continue;
    const action = acted(c);
    for (const tag of c.covers ?? []) {
      if (tag.startsWith('view:') ? action : c.observed?.includes(tag)) reached.add(tag);
    }
  }
  return [...reached].filter(tag => logic.includes(tag) || view.includes(tag)).sort();
}
