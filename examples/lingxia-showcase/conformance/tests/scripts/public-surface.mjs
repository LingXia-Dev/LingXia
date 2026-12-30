import { readFileSync } from 'node:fs';

const json = path => JSON.parse(readFileSync(new URL('../../../../../' + path, import.meta.url)));
export const publicGaps = json('examples/lingxia-showcase/conformance/tests/public-gaps.json');
export const logic = json('packages/lingxia-logic/api.json').members
  .filter(m => m.entry === 'global' && m.path.startsWith('lx.') && m.kind !== 'namespace')
  .map(m => m.path).sort();
const elements = json('contracts/view/schema.json').elements;
export const view = Object.keys(elements).map(name => 'view:' + name).sort();
export const interactive = Object.entries(elements)
  .filter(([name, element]) => element.binding || ['button', 'link'].includes(name)
    || (element.style ?? []).some(group => group === 'scroll' || group === 'overscroll'))
  .map(([name]) => 'view:' + name).sort();

export function acted(c) {
  const action = /^(page\.(click|dblclick|fill|type|press|selectOption)|gesture\.|finger\.|chrome\.tap|device\.turn)/;
  return Boolean(c.gestures?.length || c.steps?.some(s => action.test(s.name) || acted(s)));
}

// Each interaction has one reviewed owner. A click elsewhere in a case is
// insufficient. The spec itself checks the resulting UI and application state.
export function expectedApp(id) {
  if (id === 'TRANSFER-UPLOAD-AUTH-001') return 'lingxia-showcase-web';
  if (['VIEW-WEBVIEW-001', 'LOGIC-GUEST-CONTROL', 'ANDROID-MORE-ACTIONS-001'].includes(id)) return 'lingxia-conformance';
  return 'lingxia-showcase';
}

export const interactions = {
  'VIEW-WEBVIEW-001': { 'view:webview': ['page.click', 'wv-btn-hash'] },
  'VIEW-DIALOG-001': { 'view:dialog': ['page.click', 'lab-dialog-cancel'] },
  'VIEW-FOCUS-001': { 'view:popover': ['page.press', 'lab-type-input'] },
  'CANVAS-LIVE-001': { 'view:canvas': ['page.click', 'lab-calls-append'] },
  'VIDEO-QUALITY-001': { 'view:video': ['page.click', 'video-quality-720p'] },
  'VIEW-NESTED-001': {
    'view:switch': ['page.click', 'lab-nested-switch'],
    'view:button': ['page.click', 'lab-nested-remove'],
    'view:link': ['page.click', 'lab-rich-link'],
  },
  'VIEW-CONTROLS-001': {
    'view:slider': ['gesture.drag', 'lab-controls-volume'],
    'view:textarea': ['page.fill', 'lab-controls-notes'],
  },
  'VIEW-INPUT-001': { 'view:input': ['page.fill', 'One-time code'] },
  'VIEW-CHECKBOX-001': { 'view:checkbox': ['page.click', 'lab-partly-all'] },
  'VIEW-SELECT-001': { 'view:select': ['page.selectOption', 'lab-input-plan'] },
  'VIEW-LIST-001': { 'view:list': ['page.click', 'lab-choice-gamma-more'] },
  'VIEW-SCROLL-001': { 'view:scroll': ['gesture.fling', 'up'] },
};

function performed(steps, [name, target]) {
  return steps?.some(s => (s.kind === 'action' && s.status === 'passed' && s.name === name
    && s.detail?.includes(target)) || performed(s.steps, [name, target]));
}

export const behavioral = id => !/^(ARGS|SHAPE|PEND)-/.test(id);

// A recorder sees property reads too. Report reach separately from assertions.
export function evidence(cases) {
  const reached = new Set();
  for (const c of cases) {
    if (c.app_id !== expectedApp(c.id) || c.status !== 'passed' || c.flaky || c.attempts?.length > 1
        || !behavioral(c.id)) continue;
    const actions = interactions[c.id];
    for (const tag of c.covers ?? []) {
      if (tag.startsWith('view:') ? actions?.[tag] && performed(c.steps, actions[tag]) : c.observed?.includes(tag)) reached.add(tag);
    }
  }
  return [...reached].filter(tag => logic.includes(tag) || view.includes(tag)).sort();
}
