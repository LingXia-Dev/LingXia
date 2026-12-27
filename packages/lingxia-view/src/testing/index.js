// The authors' test entry: elements by role, name, text and test id, acted on with the device
// tests' verbs. Built on the wire screen; nothing here exposes a wire node or field name.
import { defaultEnv, render as renderWire, textOf } from './wire.js';

export { defaultEnv };

// The roles `getByRole` finds: `LocatorRole` in @lingxia/test, kept equal by a test.
const roles = Object.freeze(['button', 'link', 'heading', 'textbox', 'checkbox', 'switch', 'radio', 'radiogroup',
  'slider', 'img', 'list', 'listitem', 'dialog', 'alert', 'status', 'combobox', 'menu', 'menuitem', 'progressbar',
  'alertdialog', 'group', 'tooltip', 'tablist', 'tab', 'tabpanel', 'toolbar', 'tree', 'treeitem', 'listbox', 'option',
  'menuitemcheckbox', 'menuitemradio']);
const known = new Set(roles);

// Mirrors the engine's semantic projection (crates/lingxia-view/src/semantics/projection.rs).
// Authored roles a button or link keeps; any other role on one reads as a button.
const controlRoles = new Set(['gridcell', 'columnheader', 'rowheader', 'option', 'menuitem', 'tab', 'radio', 'treeitem',
  'menuitemcheckbox', 'menuitemradio', 'combobox']);
// Named only by a label; their content is not their name.
const labelOnly = new Set(['img', 'slider', 'radiogroup', 'list', 'dialog', 'alertdialog', 'group', 'combobox', 'grid',
  'listbox', 'menu', 'tablist', 'tabpanel', 'toolbar', 'tree', 'row', 'progressbar', 'video', 'webview', 'scroll']);
// Named by a label, else by their text.
const labelFirst = new Set(['heading', 'listitem', 'alert', 'status', 'tooltip', 'gridcell', 'columnheader', 'rowheader',
  'option', 'menuitem', 'tab', 'treeitem', 'menuitemcheckbox', 'menuitemradio']);
const authored = new Set(['heading', 'list', 'listitem', 'dialog', 'alert', 'grid', 'gridcell', 'columnheader', 'rowheader',
  'listbox', 'option', 'menu', 'menuitem', 'progressbar', 'combobox', 'alertdialog', 'group', 'tooltip', 'img', 'tablist',
  'tab', 'tabpanel', 'radiogroup', 'radio', 'toolbar', 'tree', 'treeitem', 'row', 'menuitemcheckbox', 'menuitemradio']);
const interactive = new Set(['button', 'link', 'checkbox', 'switch', 'input', 'textarea', 'select', 'slider']);
const composed = new Set(['button', 'checkbox', 'switch']);
const editors = new Set(['input', 'textarea']);

/** The engine's role for a node, including the ones `getByRole` does not take (`scroll`, `video`, `grid`, …); null for text and plain views. */
function engineRole(node) {
  const { tag, props } = node;
  const role = props.role;
  if (tag === 'select') return 'combobox';
  if (editors.has(tag)) return role === 'combobox' ? 'combobox' : 'textbox';
  if (tag === 'scroll' || tag === 'list') return (tag === 'list' && role == null) || role === 'list' ? 'list' : 'scroll';
  if (tag === 'slider') return 'slider';
  if (tag === 'checkbox' || tag === 'switch') return tag;
  if ((tag === 'link' || props.link === 1) && role !== 'menuitem') return 'link';
  const button = tag === 'button' || tag === 'link';
  if (role != null && (!button || controlRoles.has(role))) return authored.has(role) ? role : 'status';
  if (button || props.reorderHandle === 1) return 'button';
  const enabled = props.enabled !== 0;
  if (enabled && props.onPinch) return 'group';
  if (props.drag != null || (enabled && props.onPointer && props.ariaValueNow != null)) return 'slider';
  if (tag === 'video' || tag === 'webview') return tag;
  if (tag === 'image' || tag === 'canvas') return 'img';
  if (tag !== 'button' && node.parent?.props.topLayer != null) return 'group';
  return null;
}

/** Left out of the accessibility tree, as the engine leaves it: `getByRole` does not find it. */
function hidden(node) {
  if (node.tag === 'span' || (node.tag === 'image' && node.props.imageAlt === '')) return true;
  if (owner(node)) return true;
  for (let at = node; at; at = at.parent) {
    if (at.props.ariaHidden === 1 || at.props.inert === 1 || at.props.display === 'none') return true;
    // A `role="img"` speaks for what it draws.
    if (at !== node && at.props.role === 'img') return true;
  }
  return false;
}

// The button, checkbox or switch a node is part of: its text names that control instead.
function owner(node) {
  if (interactive.has(node.tag) || !node.parent) return null;
  return composed.has(node.parent.tag) ? node.parent : owner(node.parent);
}

function partsOf(node, parts) {
  for (const child of node.children) {
    if (interactive.has(child.tag) || child.props.ariaHidden === 1) continue;
    const part = (child.tag === 'image' ? child.props.imageAlt ?? '' : child.text ?? '').trim();
    if (part) parts.push(part);
    partsOf(child, parts);
  }
  return parts;
}

// What the engine reads as the node's text.
function spokenText(node) {
  const { tag, props } = node;
  if (composed.has(tag)) return props.ariaLabel || partsOf(node, []).join(' ') || node.text || '';
  if (editors.has(tag)) {
    const value = props.inputValue ?? '';
    if (!value) return props.placeholder ?? '';
    if (props.displayValue != null) return props.displayValue;
    return props.secure === 1 ? '\u2022'.repeat([...value].length) : value;
  }
  if (tag === 'link' && props.ariaLabel) return props.ariaLabel;
  return textOf(node);
}

function nameOf(node, role) {
  const label = node.props.ariaLabel || (node.tag === 'image' ? node.props.imageAlt : '') || '';
  if (labelOnly.has(role) || (label && (labelFirst.has(role) || editors.has(node.tag) || node.props.reorderHandle === 1))) return label;
  return spokenText(node);
}

/** Collapses white space and drops the bidi isolates a message puts around its arguments, as device locators do. */
const normalize = value => value.replace(/[\u2066-\u2069]/g, '').replace(/\s+/g, ' ').trim();
const matches = (text, expected) => {
  if (expected instanceof RegExp) { expected.lastIndex = 0; return expected.test(text); }
  return text === normalize(expected);
};
const state = value => value === undefined || value === null ? null : value === 1 || value === true;

// The node each element stands for, kept out of reach of the test.
const located = new WeakMap();

class TestElement {
  constructor(screen, node) {
    const steps = [];
    for (let at = node; at.parent; at = at.parent) steps.unshift(at.parent.children.indexOf(at));
    located.set(this, { screen, steps, tag: node.tag, testId: node.testId });
    // Own enumerable getters: `assert.deepEqual` and the console read the element's state.
    for (const [key, read] of Object.entries(fields)) Object.defineProperty(this, key, { enumerable: true, get: () => read(nodeOf(this)) });
  }

  [Symbol.for('nodejs.util.inspect.custom')]() {
    try { return `TestElement ${describe(nodeOf(this))}`; } catch { return 'TestElement (no longer on screen)'; }
  }
}

const fields = {
  role: node => { const role = engineRole(node); return known.has(role) && !hidden(node) ? role : null; },
  name: node => normalize(nameOf(node, engineRole(node))),
  text: node => normalize(textOf(node)),
  value: node => {
    const { tag, props } = node;
    if (editors.has(tag) || tag === 'select') return props.inputValue ?? '';
    if (tag === 'slider') return props.sliderValue ?? null;
    return props.ariaValueNow ?? null;
  },
  checked: node => {
    if (node.tag === 'checkbox' || node.tag === 'switch') return node.props.mixed === 1 ? 'mixed' : node.props.checked === 1;
    return state(node.props.ariaChecked);
  },
  disabled: node => {
    if (node.props.enabled === 0 || node.props.ariaDisabled === 1) return true;
    for (let at = node; at; at = at.parent) if (at.props.inert === 1) return true;
    return false;
  },
  expanded: node => state(node.props.ariaExpanded),
  selected: node => state(node.props.ariaSelected),
  testId: node => node.testId,
};

// The element's node in the current render, found where it was; a changed tree throws rather than act on another element.
function nodeOf(element) {
  const at = located.get(element);
  if (!at) throw TypeError('not an element from this screen');
  const node = at.steps.reduce((parent, index) => parent?.children[index], at.screen.root);
  if (!node || node.tag !== at.tag || node.testId !== at.testId)
    throw Error(`the <${at.tag}>${at.testId ? ` data-testid="${at.testId}"` : ''} found earlier is no longer on screen; query it again`);
  return node;
}

function describe(node) {
  const role = fields.role(node);
  const name = fields.name(node);
  return `${role ?? `<${node.tag}>`}${name ? ` ${JSON.stringify(name.slice(0, 40))}` : ''}${node.testId ? ` [data-testid="${node.testId}"]` : ''}`;
}

const list = items => [...new Set(items)].slice(0, 20).join(', ') + (new Set(items).size > 20 ? ', …' : '');

const siteOf = url => { try { const { protocol, hostname } = new URL(url); return /^https?:$/.test(protocol) ? hostname : ''; } catch { return ''; } };

/** What a device sends for a test's `<webview>` event: what the box shows comes before the event that changed it. */
function webViewEvents(src, event) {
  const failure = event?.type === 'error' ? event : event?.error;
  if (failure && typeof failure.recoverable !== 'boolean') throw TypeError('webview: an error says whether it is `recoverable`');
  const state = { type: 'state', src, loading: false, host: '', canGoBack: false, url: '', title: '', error: null };
  switch (event?.type) {
    case 'message': return Object.hasOwn(event, 'json') ? event
      : { type: 'message', json: JSON.stringify(event.data ?? null), origin: event.origin ?? 'lxapp' };
    case 'state': {
      if ((event.status === 'failed') !== (event.error != null)) throw TypeError('webview: a state has `error` exactly while `status` is "failed"');
      return { ...state, loading: event.status === 'pending', ...event };
    }
    case 'load': return [{ ...state, status: 'done', host: siteOf(event.url), url: event.url, title: event.title ?? '' }, event];
    case 'error': return event.reason === 'messageBacklogFull' ? event : [{ ...state, status: 'failed', error: event }, event];
    default: return event;
  }
}

const defaultVideoStatus = Object.freeze({
  loadState: 'ready', currentTime: 0, duration: null, paused: true, ended: false, buffering: false, seeking: false,
  bufferedAhead: 0, videoWidth: 0, videoHeight: 0, playbackRate: 1, volume: 1, muted: false, quality: 'auto', qualities: [], error: null,
});

/**
 * Builds `page` with the View compiler and renders it in Node; see `@lingxia/view/testing`'s declarations.
 */
export async function render(page, view, options) {
  const wire = await renderWire(page, view, options);
  const videoStates = new Map();
  const element = node => new TestElement(wire, node);
  const one = (found, what, onScreen) => {
    if (found.length === 1) return element(found[0]);
    if (found.length === 0) throw Error(`no element ${what}; on screen: ${onScreen() || 'none'}`);
    throw Error(`${found.length} elements ${what}:\n${found.map(node => `  ${describe(node)}`).join('\n')}`);
  };
  const maybe = (found, what) => {
    if (found.length > 1) throw Error(`${found.length} elements ${what}:\n${found.map(node => `  ${describe(node)}`).join('\n')}`);
    return found.length ? element(found[0]) : null;
  };

  const byRole = (role, options = {}) => {
    if (!known.has(role)) throw TypeError(`getByRole: unknown role ${JSON.stringify(role)}; known: ${roles.join(', ')}`);
    const { name, selected, ...rest } = options;
    const extra = Object.keys(rest);
    if (extra.length) throw TypeError(`getByRole takes name and selected, not ${extra.join(', ')}`);
    return wire.nodes.filter(node => fields.role(node) === role
      && (name === undefined || matches(fields.name(node), name))
      && (selected === undefined || (fields.selected(node) === true) === selected));
  };
  const roleWhat = (role, { name, selected } = {}) =>
    `with role ${role}${name === undefined ? '' : ` named ${name instanceof RegExp ? name : JSON.stringify(name)}`}${selected === undefined ? '' : `, selected ${selected}`}`;
  const rolesOnScreen = () => list(wire.nodes.filter(node => fields.role(node)).map(describe));
  // The innermost elements whose text is `text`, so a wrapper is not a second match.
  const byText = text => {
    const has = node => matches(normalize(textOf(node)), text);
    return wire.nodes.filter(node => has(node) && !node.children.some(has));
  };
  const textWhat = text => `with text ${text instanceof RegExp ? text : JSON.stringify(text)}`;
  const textsOnScreen = () => list(wire.nodes.filter(node => node.text?.trim()).map(node => JSON.stringify(normalize(node.text))));
  const byTestId = id => wire.nodes.filter(node => node.testId === id);
  // `data-test-id` is a data attribute like any other, not a test id.
  const misspelled = id => (wire.nodes.some(node => node.props.dataAttributes?.['test-id'] === id)
    ? `; an element has data-test-id="${id}": write data-testid` : '');
  const testIdsOnScreen = () => list(wire.nodes.filter(node => node.testId).map(node => node.testId));

  const usable = (element, verb) => {
    const node = nodeOf(element);
    if (fields.disabled(node)) throw Error(`${verb}: ${describe(node)} is disabled`);
    return node;
  };
  const editor = (element, verb) => {
    const node = usable(element, verb);
    if (!editors.has(node.tag)) throw Error(`${verb}: ${describe(node)} is not a text field`);
    if (node.props.readOnly === 1) throw Error(`${verb}: ${describe(node)} is read-only`);
    return node;
  };
  const toggle = (element, checked, verb) => {
    const node = usable(element, verb);
    if (node.tag !== 'checkbox' && node.tag !== 'switch') throw Error(`${verb}: ${describe(node)} is not a checkbox or switch`);
    wire.toggle(node, checked);
  };
  const click = (element, options) => {
    const node = usable(element, 'click');
    if (node.tag === 'checkbox' || node.tag === 'switch') return toggle(element, undefined, 'click');
    if (node.tag === 'select') throw Error(`click: ${describe(node)} is a select; use selectOption`);
    // A press lands on the element under the finger: the nearest one that hears it.
    let target = node;
    while (target && !target.props.onClick) target = target.parent;
    if (!target) throw Error(`click: nothing at ${describe(node)} or around it has onClick`);
    wire.press(target, options);
  };
  const act = verb => (element, ...rest) => wire[verb](usable(element, verb), ...rest);

  return {
    getByRole: (role, options) => one(byRole(role, options), roleWhat(role, options), rolesOnScreen),
    queryByRole: (role, options) => maybe(byRole(role, options), roleWhat(role, options)),
    getAllByRole(role, options) {
      const found = byRole(role, options);
      if (!found.length) throw Error(`no element ${roleWhat(role, options)}; on screen: ${rolesOnScreen() || 'none'}`);
      return found.map(element);
    },
    queryAllByRole: (role, options) => byRole(role, options).map(element),
    getByText: text => one(byText(text), textWhat(text), textsOnScreen),
    queryByText: text => maybe(byText(text), textWhat(text)),
    getAllByText(text) {
      const found = byText(text);
      if (!found.length) throw Error(`no element ${textWhat(text)}; on screen: ${textsOnScreen() || 'none'}`);
      return found.map(element);
    },
    queryAllByText: text => byText(text).map(element),
    getByTestId: id => one(byTestId(id), `with data-testid="${id}"`, () => (testIdsOnScreen() || 'none') + misspelled(id)),
    queryByTestId: id => maybe(byTestId(id), `with data-testid="${id}"`),

    click,
    fill: (element, text) => wire.type(editor(element, 'fill'), text),
    type(element, text) {
      // One change per character, each on the value the field holds after the last.
      for (const character of text) {
        const node = editor(element, 'type');
        wire.type(node, (node.props.inputValue ?? '') + character);
      }
    },
    press(element, key, at) {
      const node = usable(element, 'press');
      if (editors.has(node.tag)) {
        if (node.props.onKeyDown) return wire.key(node, key, at);
        if (key === 'Enter' && node.tag === 'input' && node.props.onSubmit) { wire.submit(node); return { prevented: false }; }
        throw Error(`press: ${describe(node)} lists no keys; Enter submits an input with onSubmit, type() enters text`);
      }
      const space = key === ' ' || key === 'Space';
      if ((node.tag === 'checkbox' || node.tag === 'switch') && space) { toggle(element, undefined, 'press'); return { prevented: false }; }
      if ((key === 'Enter' || space) && node.props.onClick) { wire.press(node, { source: 'keyboard' }); return { prevented: false }; }
      throw Error(`press: ${describe(node)} takes no ${JSON.stringify(key)}`);
    },
    selectOption(element, value) {
      const node = usable(element, 'selectOption');
      if (node.tag !== 'select') throw Error(`selectOption: ${describe(node)} is not a select`);
      const options = node.props.selectOptions ?? [];
      const option = options.find(option => option.value === value) ?? options.find(option => option.label === value);
      if (!option) throw Error(`selectOption: ${describe(node)} has no option ${JSON.stringify(value)}; options: ${list(options.map(option => JSON.stringify(option.value)))}`);
      if (option.disabled) throw Error(`selectOption: the option ${JSON.stringify(option.value)} is disabled`);
      wire.select(node, option.value);
    },
    toggle: (element, checked) => toggle(element, checked, 'toggle'),
    slide: act('slide'),
    submit: act('submit'),
    hold: act('hold'),
    focus: (element, options) => wire.focus(nodeOf(element), options),
    blur: (element, options) => wire.blur(nodeOf(element), options),
    selectText: (element, ...rest) => wire.selectText(nodeOf(element), ...rest),
    paste: act('paste'),
    drop: act('drop'),
    dragOver: act('dragOver'),
    image: (element, ...rest) => wire.image(nodeOf(element), ...rest),
    video(element, { status = {}, events = [] } = {}) {
      const node = nodeOf(element);
      if (node.tag !== 'video') throw Error(`video: ${describe(node)} is not a <video>`);
      const key = node.props.videoSession ?? node.testId ?? node;
      const base = videoStates.get(key) ?? defaultVideoStatus;
      const merged = { ...base, ...status };
      videoStates.set(key, merged);
      wire.video(node, merged, events);
    },
    webview(element, input = []) {
      const node = nodeOf(element);
      if (node.tag !== 'webview') throw Error(`webview: ${describe(node)} is not a <webview>`);
      const list = Array.isArray(input) ? input : [input];
      wire.webview(node, list.flatMap(entry => webViewEvents(node.props.webSrc, entry)));
    },
    takeWebViewCommands: element => wire.takeWebViewCommands(nodeOf(element)),
    scrollEdge: (element, ...rest) => wire.scrollEdge(nodeOf(element), ...rest),
    visible: (element, items) => wire.visible(nodeOf(element), items),
    snap: (element, index) => wire.snap(nodeOf(element), index),
    pointer: (element, event) => wire.pointer(nodeOf(element), event),
    pinch: (element, event) => wire.pinch(nodeOf(element), event),
    wheel: (element, event) => wire.wheel(nodeOf(element), event),
    adjust: act('adjust'),
    layout: (element, box) => wire.layout(nodeOf(element), box),
    drag: (element, event) => wire.drag(nodeOf(element), event),
    reorder: (element, fromIndex, toIndex) => wire.reorder(nodeOf(element), fromIndex, toIndex),

    escape: reason => wire.escape(reason),
    requestLeave: reason => wire.requestLeave(reason),
    command: keys => wire.command(keys),
    haptics: () => wire.haptics(),
    get clipboard() { return wire.clipboard; },
    takeRequests: () => wire.takeRequests(),
    get now() { return wire.now; },
    advance: ms => wire.advance(ms),
    rerender: view => wire.rerender(view),
    settle: () => wire.settle(),
    async waitFor(assertion, { timeoutMs = 1000, stepMs = 50 } = {}) {
      if (typeof assertion !== 'function') throw TypeError('waitFor takes an assertion callback');
      if (!Number.isFinite(timeoutMs) || timeoutMs < 0) throw TypeError('waitFor: timeoutMs must be 0 or more');
      if (!Number.isFinite(stepMs) || stepMs <= 0) throw TypeError('waitFor: stepMs must be greater than 0');
      let elapsed = 0;
      for (;;) {
        await wire.settle();
        try {
          return await assertion();
        } catch (error) {
          if (elapsed >= timeoutMs) throw error;
          const delta = Math.min(stepMs, timeoutMs - elapsed);
          wire.advance(delta);
          elapsed += delta;
        }
      }
    },
  };
}
