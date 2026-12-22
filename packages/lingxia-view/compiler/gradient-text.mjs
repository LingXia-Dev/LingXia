// Text on a gradient with an app color among its stops names an `on-` pair, measured against
// every opaque stop in each look the theme resolves to.

const channel = value => {
  const c = value / 255;
  return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
};
const luminance = hex => {
  const [r, g, b] = [1, 3, 5].map(at => channel(parseInt(hex.slice(at, at + 2), 16)));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const contrast = (a, b) => {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
};

const opaqueName = color => typeof color === 'string' && !color.startsWith('#') && !color.includes('/');
const opaqueHex = color => typeof color === 'string' && /^#[0-9a-f]{6}(?:ff)?$/i.test(color) ? color.slice(0, 7) : null;
const appStopName = color => color.slice(4).split('/')[0];

function checkState(state, looks) {
  if (state.bgNone) return [];
  const stops = ['fromColor', 'viaColor', 'toColor'].map(key => state.stops[key]).filter(Boolean);
  const label = state.label;
  // Clipped text (`text-transparent`) is painted by the gradient itself.
  if (!label || /^#[0-9a-f]{6}00$/i.test(label.color) || !stops.some(stop => stop.color.startsWith('app.'))) return [];
  const pair = label.color.replace(/^app\./, '');
  if (!pair.startsWith('on-') || !opaqueName(label.color)) {
    const stop = appStopName(stops.find(s => s.color.startsWith('app.')).color);
    return [`VIEW_COLOR: ${label.name} on a gradient over an app color cannot be checked; name the stop's pair, such as text-on-${stop}`];
  }
  const translucent = stops.find(stop => !opaqueName(stop.color) && !opaqueHex(stop.color));
  if (translucent) {
    return [`VIEW_COLOR: ${label.name} on a gradient with translucent stop ${translucent.name} cannot be checked; use opaque stops under text`];
  }
  if (!looks) return [];
  let worst;
  for (const [look, colors] of Object.entries(looks)) {
    const needed = look.startsWith('high-contrast') ? 7 : 4.5;
    const ink = colors[label.color];
    for (const stop of stops) {
      const ground = opaqueHex(stop.color) ?? (opaqueName(stop.color) && colors[stop.color]);
      if (!ink || !ground) continue;
      const ratio = contrast(ink, ground);
      if (ratio + 1e-9 < needed && (!worst || ratio < worst.ratio)) worst = { ratio, needed, look, stop: stop.name };
    }
  }
  return worst ? [`VIEW_COLOR: ${label.name} is ${worst.ratio.toFixed(2)}:1 on ${worst.stop} in ${worst.look}; text on a gradient needs ${worst.needed.toFixed(1)}:1 against every stop`] : [];
}

/**
 * Problems with the text color of one element's classes over its gradient. `looks` maps each look
 * (`light`, `dark`, `high-contrast-light`, `high-contrast-dark`) to wire color names and their hex;
 * without it only the pairing is checked.
 */
export function gradientTextProblems(names, rulesByName, looks) {
  const emptyState = () => ({ stops: {}, label: null, bgNone: false });
  const base = emptyState();
  const conditionals = new Map();

  const applyRule = (target, name, rule) => {
    if (rule.style?.backgroundImage === 'none') {
      target.bgNone = true;
      target.stops = {};
    }
    if (rule.gradient) {
      target.bgNone = false;
      for (const key of ['fromColor', 'viaColor', 'toColor']) {
        if (rule.gradient[key]) target.stops[key] = { name, color: rule.gradient[key] };
      }
    }
    if (rule.style?.color) target.label = { name, color: rule.style.color };
  };

  for (const name of names) {
    for (const rule of rulesByName.get(name) ?? []) {
      if (!rule || rule.error || rule.when?.state === 'disabled') continue;
      const keys = Object.keys(rule.when ?? {});
      if (!keys.length) {
        applyRule(base, name, rule);
      } else {
        const whenKey = JSON.stringify(Object.fromEntries(keys.sort().map(k => [k, rule.when[k]])));
        if (!conditionals.has(whenKey)) conditionals.set(whenKey, emptyState());
        applyRule(conditionals.get(whenKey), name, rule);
      }
    }
  }

  const problems = [...checkState(base, looks)];
  for (const cond of conditionals.values()) {
    const merged = {
      bgNone: cond.bgNone || (!Object.keys(cond.stops).length && base.bgNone),
      stops: cond.bgNone ? {} : { ...base.stops, ...cond.stops },
      label: cond.label ?? base.label,
    };
    for (const problem of checkState(merged, looks)) {
      if (!problems.includes(problem)) problems.push(problem);
    }
  }
  return problems;
}
