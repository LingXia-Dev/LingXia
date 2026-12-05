// Colour checks over the one `<color>` grammar in css-color.js, for every slot that takes a colour.
import { parseColor, wireColor } from './css-color.js';

function appNames(parsed, out = []) {
  if (parsed.kind === 'app') out.push(parsed.app);
  else if (parsed.kind === 'light-dark') { appNames(parsed.light, out); appNames(parsed.dark, out); }
  else if (parsed.kind === 'mix') { appNames(parsed.a.color, out); appNames(parsed.b.color, out); }
  return out;
}

const appList = appColors => appColors?.size ? `; this app's colours: ${[...appColors].map(name => `app.${name}`).join(', ')}` : '';
const named = (where, message) => where ? `VIEW_COLOR: ${where}: ${message.replace(/^VIEW_COLOR: /, '')}` : message;

/**
 * Why `value` is not a colour, or undefined. With `appColors`, the names the app's theme declares,
 * every `app.` name in it must be one of them.
 */
export function colorProblem(value, where, appColors, { current = true } = {}) {
  const parsed = parseColor(value);
  if (parsed.kind === 'invalid' || parsed.kind === 'unsupported') return named(where, parsed.message);
  if (!current && parsed.kind === 'current') return named(where, 'currentColor in a gradient stop is valid CSS but not supported; name the colour');
  const missing = appColors && appNames(parsed).find(name => !appColors.has(name));
  return missing === undefined || missing === false ? undefined : named(where, `app.${missing} is not in this app's theme${appList(appColors)}`);
}

/**
 * `value` as the wire carries it; throws `VIEW_COLOR` naming `where` for one the grammar refuses.
 * Gradient stops have no element colour to follow, so they pass `{ current: false }`.
 */
export function lowerColor(value, where, { current = true } = {}) {
  const parsed = parseColor(value);
  const wire = wireColor(parsed);
  if (wire === undefined) throw Error(named(where, parsed.message));
  if (!current && wire === 'currentColor') throw Error(named(where, 'currentColor in a gradient stop is valid CSS but not supported; name the colour'));
  return wire;
}

export const defaultSeries = ['chart-1', 'chart-2', 'chart-3', 'chart-4', 'chart-5'];
