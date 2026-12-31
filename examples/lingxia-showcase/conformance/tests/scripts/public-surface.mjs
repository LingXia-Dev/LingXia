import tables from '../argument-members.json' with { type: 'json' };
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
  if (Object.hasOwn(galleryActions, id)) return 'liuli-gallery';
  if (id === 'TRANSFER-UPLOAD-AUTH-001') return 'lingxia-showcase-web';
  if (['IOS-CAPSULE-LANDSCAPE-001', 'VIEW-WEBVIEW-001', 'LOGIC-GUEST-CONTROL', 'ANDROID-MORE-ACTIONS-001'].includes(id)) return 'lingxia-conformance';
  return 'lingxia-showcase';
}

export const galleryActions = {
  'GALLERY-SEARCH-001': { 'view:input': ['page.fill', 'home-search'] },
  'GALLERY-SLIDER-001': { 'view:slider': ['gesture.drag', 'Volume'] },
};

export const interactions = {
  ...galleryActions,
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
  'VIEW-SCROLL-EDGES-001': { 'view:scroll': ['gesture.swipe', ''] },
  'VIEW-SCROLL-001': { 'view:scroll': ['gesture.fling', 'up 4000px/s'] },
};

// The runner's eval recorder must see the owner reach its own API.
export const requiredReads = {
  'LOGIC-THEME-PREVIEW-001': ['lx.control.preferences.theme.check', 'lx.control.preferences.theme.repair', 'lx.control.preferences.theme.withColor'],
  'LOGIC-THEME-PREFERENCE-001': ['lx.control.preferences.theme.get', 'lx.control.preferences.theme.set', 'lx.control.preferences.theme.watch'],
  'FS-PICK-IMAGES': ['lx.pick.file', 'lx.pick.media', 'lx.pick.capture'],
  'FS-PICK-MULTIPLE': ['lx.pick.files'],
  'LOGIC-GUEST-CONTROL': ['lx.control.update.claim', 'lx.control.exit'],
  'ANDROID-PICK-DIRECTORY-001': ['lx.pick.directory'],
  'ANDROID-MORE-ACTIONS-001': ['lx.app.moreActions.replace'],
  'TODO-RESTART-001': ['lx.storage.get'],
  'LOGIC-PREFERENCE-WATCH-001': ['lx.app.language.get', 'lx.app.language.watch', 'lx.control.preferences.language.watch',
    'lx.app.appearance.watch', 'lx.control.preferences.appearance.watch'],
  'LOGIC-001': ['lx.device.screen.get', 'lx.network.status.get', 'lx.device.systemSettings'],
  'LOGIC-002': ['lx.network.status.watch', 'lx.network.wifi.onChange'],
  'LOGIC-007': ['lx.storage.clear', 'lx.storage.list', 'lx.storage.get', 'lx.storage.set'],
  'LOGIC-003': ['lx.storage.set', 'lx.storage.get', 'lx.storage.delete'],
  'LOGIC-STORAGE-ATOMIC': ['lx.storage.set', 'lx.storage.get', 'lx.storage.has'],
  'LOGIC-LIVE-001': ['lx.device.timeZone.watch', 'lx.device.screen.watch', 'lx.device.hourCycle.watch'],
  'LOGIC-FS-BINARY': ['lx.fs.copy', 'lx.fs.write', 'lx.fs.remove'],
  'AUT-NET-010': ['lx.network.sse'],
  'TRANSFER-UPLOAD-AUTH-001': ['lx.network.download', 'lx.network.upload'],
  'TRANSFER-DOWNLOAD-001': ['lx.network.download'],
  'NAV-REUSE-001': ['lx.nav.current.watch', 'lx.nav.go'],
};
export const requirements = id => Object.hasOwn(requiredReads, id) ? requiredReads[id] : Object.keys(interactions[id] ?? {});

export const argumentsById = new Map(Object.keys(tables).map(api => ['ARGS-' + api.slice(3).replaceAll('.', '-').toUpperCase(), api]));

export function assertionCount(node) {
  return (node.assertions ?? []).filter(a => a.passed === true).length
    + (node.steps ?? []).reduce((count, step) => count + assertionCount(step), 0);
}

export function proofProblem(item) {
  const required = requirements(item.id);
  const argument = argumentsById.get(item.id);
  if (!required.length && !argument) return;
  if (!(item.assertions > 0)) return 'no assertion';
  if (argument && !item.argumentClaims?.includes('args:' + argument)) return 'unobserved';
  if (required.some(tag => !item.reached?.includes(tag))) return 'unobserved';
  if (required.some(tag => tag.startsWith('view:'))) {
    if (!item.renderers?.includes('gpu')) return 'missing GPU renderer';
    if (item.dropped > 0) return 'dropped input';
  }
}

export function verifiedOwner(item) {
  if (item.status !== 'passed' || item.app_id !== expectedApp(item.id) || item.flaky || item.attempts?.length > 1) return false;
  return !proofProblem({ id: item.id, reached: evidence([item]), assertions: assertionCount(item),
    renderers: item.renderers, dropped: item.act_dropped, argumentClaims: item.covers });
}

function matchesTarget(detail, name, target) {
  if (typeof detail !== 'string') return false;
  if (name === 'gesture.fling' || name === 'gesture.swipe') return detail === target;
  const locator = detail.split(' value=')[0];
  if (target === 'One-time code' || target === 'Volume') return locator.includes(' name="' + target + '"');
  return locator.includes('[data-testid="' + target + '"]');
}

function performed(steps, [name, target]) {
  return steps?.some(s => (s.kind === 'action' && s.status === 'passed' && s.name === name
    && matchesTarget(s.detail, name, target)) || performed(s.steps, [name, target]));
}

export const behavioral = id => !/^(ARGS|SHAPE|PEND)-/.test(id);

// A recorder sees property reads too. Report reach separately from assertions.
export function evidence(cases) {
  const reached = new Set();
  for (const c of cases) {
    if (c.app_id !== expectedApp(c.id) || c.status !== 'passed' || c.flaky || c.attempts?.length > 1
        || !behavioral(c.id)) continue;
    // Coordinate swipes have no locator detail. Check the delivered input as well.
    if (c.id === 'VIEW-SCROLL-EDGES-001' && !c.gestures?.some(g => g.api === 'swipe' && g.events > 0)) continue;
    const actions = interactions[c.id];
    for (const tag of c.covers ?? []) {
      if (tag.startsWith('view:') ? actions?.[tag] && performed(c.steps, actions[tag]) : c.observed?.includes(tag)) reached.add(tag);
    }
  }
  return [...reached].filter(tag => logic.includes(tag) || view.includes(tag)).sort();
}
