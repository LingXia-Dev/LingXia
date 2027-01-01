// What an editor offers and says in a theme file: the JSON Schemas of an lxapp's `theme.json` and of
// an app's `themes/<id>.json`. The shared reader (lingxia-theme)
// has the last word. A CLI test holds both to the same keys. Where they differ, no theme people
// write does: the schema refuses spaces around a value and a ground named twice, the CLI does not.

// VS Code's service ignores what stands beside a `$ref`, sorts by `suggestSortText`, and reads
// `errorMessage` on a branch of `anyOf`, never on the `anyOf` itself.
import { namedColors } from '../../packages/lingxia-view/src/style/css-color.js';
import { groundRoles } from './schema.mjs';

const ref = (name, rest = {}) => ({ ...rest, allOf: [{ $ref: `#/definitions/${name}` }] });
const sorted = entries => Object.fromEntries(Object.entries(entries)
  .map(([key, value], at) => [key, { ...value, suggestSortText: String(at + 1).padStart(2, '0') }]));
const refused = errorMessage => ({ not: {}, doNotSuggest: true, errorMessage });

const auto = { enum: ['auto'], description: 'LingXia makes the color as if no file named it in this look.' };
const automatic = field => ({ anyOf: [auto, field] });
const COLOR = 'A color such as "#2563eb", or "auto".';
const ONE = 'A color such as "#2563eb", "auto", or { "light": "#1d4ed8", "dark": "#8ab4ff" }.';
const NAMED = {
  ground: 'Write "auto" or name the look, such as { "light": "#ffffff" }.',
  ink: 'Write "auto" or name the look, such as { "light": "#222222" }.',
};
const LIST = '"auto" or up to 8 colors in order, such as ["#2563eb", "#c2410c"], or one list for each look.';
const RADIUS = 'A number of pixels from 0 to 24, or single steps such as { "lg": 12 }.';
const SIZE = 'A size and the height of its line such as "16/24", or the size alone.';

// `kind` is how the color is written: `ground` and `ink` name their look, `one` needs one color,
// `plain` is used in both looks as it is, `list` is up to eight.
const chosen = {
  canvas: ['ground', 'The floor of a page, behind everything.'],
  surface: ['ground', 'What lies on the floor: cards, fields, bars.'],
  'surface-raised': ['ground', 'A card or panel lifted off a surface.'],
  'surface-sunken': ['ground', 'A field or a group set into the page.'],
  line: ['ground', 'Thin separators and card borders.'],
  'line-strong': ['ground', 'Borders of what can be touched: fields, checkboxes. 3:1 on its ground.'],
  text: ['ink', 'Text.'],
  'text-muted': ['ink', 'Secondary text, still to be read.'],
  'text-faint': ['ink', 'Disabled text and small marks, never words to read.'],
  danger: ['one', 'Errors and what destroys something.'],
  success: ['one', 'What went well.'],
  warning: ['one', 'What needs care.'],
  info: ['one', 'Notices that are neither good nor bad. LingXia uses blue, or your accent when that is blue.'],
};
const shell = ['ground', 'Computed from `canvas`. What the app draws around its pages: window, sidebar, rail.'];
const computed = {
  chart: ['list', 'Computed from `accent`. The colors of charts, up to 8 in order.'],
  hue: ['list', 'Computed to stand apart from each other. The colors of tags and avatars, up to 8 in order.'],
  'accent-solid': ['one', 'Computed from `accent`. A button fill with white or near-black text that reads at rest, on hover and when pressed.'],
  'accent-soft': ['ground', 'Computed from `accent`. The ground of a selected row or a tag.'],
  'on-accent-soft': ['ink', 'Computed to read. Text on `accent-soft`.'],
  focus: ['one', 'Computed from `accent`. The ring around what the keyboard is on.'],
  'surface-overlay': ['ground', 'Computed from `surface-raised`. Menus, dialogs, sheets, and the floor of a page shown as one.'],
  'danger-solid': ['one', 'Computed from `danger`. A button that destroys something; in dark it is deeper than `danger`.'],
  'danger-soft': ['ground', 'Computed from `danger`. The ground of an error.'],
  'success-soft': ['ground', 'Computed from `success`. The ground of a success message.'],
  'warning-soft': ['ground', 'Computed from `warning`. The ground of a warning.'],
  'info-soft': ['ground', 'Computed from `info`. The ground of a notice.'],
  shadow: ['plain', 'LingXia uses black. The color of shadows; each shadow sets its own strength.'],
  scrim: ['plain', 'Computed from `canvas`. What dims the page behind a dialog.'],
};

/** How a theme file stands to `role`, for the table of roles. */
export function inTheme(role) {
  if (role === 'accent' || Object.hasOwn(chosen, role)) return 'yours to choose';
  const list = role.match(/^(chart|hue)-\d$/);
  if (list) return `computed, or written in the list \`${list[1]}\``;
  return Object.hasOwn(computed, role) ? 'computed, may be written' : 'computed';
}

const single = { label: '"#…"', body: '#$1' };
const pair = value => ({ label: 'light and dark', body: { light: value(1), dark: value(2) } });
const alone = (look, value) => ({ label: `only ${look}`, body: { [look]: value(1) } });
const hex = at => `#$${at}`, series = at => [`#$${at}`];
const named = [pair(hex), alone('light', hex), alone('dark', hex)];
const snippets = {
  ground: named, ink: named, one: [single, pair(hex)], plain: [single, pair(hex)],
  list: [{ label: '["#…"]', body: series(1) }, pair(series)],
};
const definition = { ground: 'ground', ink: 'ink', one: 'one', plain: 'one', list: 'lists' };
const entry = ([kind, description]) => ref(definition[kind], { description, defaultSnippets: snippets[kind] });

const looks = (value, light, dark, errorMessage) => ({
  type: 'object', additionalProperties: false, minProperties: 1, errorMessage,
  properties: sorted({ light: ref(value, { description: light, defaultSnippets: value === 'color' ? [single] : [{ label: '["#…"]', body: series(1) }] }), dark: ref(value, { description: dark, defaultSnippets: value === 'color' ? [single] : [{ label: '["#…"]', body: series(1) }] }) }),
});
const color = errorMessage => ({
  type: 'string', format: 'color', errorMessage, patternErrorMessage: errorMessage,
  pattern: '^(#([0-9a-fA-F]{3,4}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})|[a-zA-Z]+|[a-zA-Z][a-zA-Z-]*\\(.*\\))$',
});
const kept = look => `In ${look}, exactly this. Left out: as if this color were not in the file.`;
const made = look => `In ${look}, exactly this. If no file names this look, LingXia fits the other look to it.`;

/**
 * The schema of a theme file, `host`: of an app's. `contract` is the View contract's schema, `pack`
 * the default theme.
 */
export function themeFileSchema(contract, pack, host) {
  const colors = { ...chosen, ...(host ? { shell } : {}), ...computed };
  const known = Object.keys(colors).join('|');
  const word = contract.roles.filter(role => !Object.hasOwn(colors, role.name) && role.name !== 'accent' && role.name !== 'shell'
    && !/^(chart|hue)-\d$/.test(role.name)).map(role => role.name);
  const grounds = groundRoles(contract).map(role => role.name);
  const { scale: sizes, leading: heights } = pack.type, radii = pack.shape.radius, times = pack.motion;
  const corners = { sm: 'checkboxes', md: 'segments', lg: 'buttons and fields', xl: 'cards', '2xl': 'dialogs', '3xl': 'the largest, such as a sheet' };
  const file = '^\\.\\.?/.*\\.([tT][tT][fF]|[oO][tT][fF])$', FACE = 'A .ttf or .otf file such as "./fonts/brand.ttf", a list of them, or "system".';
  const left = host ? 'Left out: the system\'s.' : 'Left out: that of the app the lxapp runs in.';
  const steps = (description, properties, errorMessage) => ({
    description, type: 'object', additionalProperties: false, properties: sorted(properties), ...(errorMessage ? { errorMessage } : {}),
  });
  const face = use => ({
    description: `${use} ${left}`, errorMessage: FACE,
    anyOf: [
      { enum: ['system'] },
      { type: 'string', pattern: file, patternErrorMessage: FACE },
      { type: 'array', minItems: 1, uniqueItems: true, items: { type: 'string', pattern: file, patternErrorMessage: FACE } },
    ],
    defaultSnippets: [{ label: '"./…"', body: './$1' }, { label: '["./…"]', body: ['./$1'] }, { label: '"system"', body: 'system' }],
  });
  const own = {
    light: ref('ownPaint', { description: made('light'), defaultSnippets: [single] }),
    dark: ref('ownPaint', { description: made('dark'), defaultSnippets: [single] }),
    use: {
      description: 'What it is for; the build checks that it can be read or seen there.',
      enum: ['text', 'graphic', 'fill'],
      enumDescriptions: ['Words. 4.5:1 on its grounds.', 'A line, a dot, a bar. 3:1 on its grounds.', 'A ground with text on it, which takes `text-on-` and its name.'],
      errorMessage: '"text", "graphic" or "fill".',
    },
    on: {
      description: 'What it is drawn on. Left out: canvas and surface. Either one includes surface-overlay, for a page shown as a sheet.', type: 'array', minItems: 1, uniqueItems: true,
      items: { enum: grounds, errorMessage: 'canvas, a surface or a soft color such as accent-soft.' },
    },
  };
  const words = 'accent|surface|line|text|danger|success|warning|info|chart|hue|shell|media';
  const properties = sorted({
    glass: {
      enum: ['auto', 'solid'],
      description: '`solid` draws glass as a plain fill on every device; `auto` leaves it to the device, and undoes a `solid` this theme extends. How glass looks is not a theme\'s to say.' + (host ? ' On a desktop, `solid` also makes the sidebar plain `shell`.' : ''),
      errorMessage: '"auto" or "solid".',
    },
    accent: {
      description: 'The color of buttons, links and what is selected. LingXia fits a single color to both looks. A look you name is used exactly as you wrote it.',
      anyOf: [auto, color(ONE), looks('color', made('light'), made('dark'), ONE)],
      defaultSnippets: snippets.one,
    },
    colors: {
      description: 'The other colors, and colors of your own. Grounds, lines and text name their look. A look you name is used exactly. High contrast may move it.',
      type: 'object',
      properties: {
        ...sorted(Object.fromEntries(Object.entries(colors).map(([name, each]) => [name, entry(each)]))),
        ...(host ? {} : { shell: refused('Only the theme of an app has shell; an lxapp sets canvas, the floor of its pages.') }),
        '*': {
          enum: ['auto'],
          description: 'Compute LingXia\'s colors in both looks except where you name them here. The grounds take a light tint of the accent. The accent and your own colors stay.',
          errorMessage: 'Under colors, "*" takes only "auto" and applies to both looks.',
        },
      },
      patternProperties: {
        '^accent$': refused('accent stands beside "colors", at the top of the file.'),
        '^(light|dark)$': refused('The look goes inside the color: "canvas": { "light": "#faf6f0", "dark": "#161210" }.'),
        '^chart-[1-8]$': refused('The colors of charts are one list: "chart": ["#2563eb", "#c2410c"].'),
        '^hue-[1-8]$': refused('The hues are one list: "hue": ["#2563eb", "#c2410c"].'),
        [`^(${word.join('|')})$`]: refused('Not written: LingXia computes it. `lingxia theme check` says from what.'),
        [`^on-(?!(${[...word, ...Object.keys(colors)].filter(name => name.startsWith('on-')).map(name => name.slice(3)).join('|')})$)`]:
          ref('one', { description: 'The text on your fill of this name. Left out: the text that reads there.', defaultSnippets: snippets.plain }),
        [`^(?!(${known}|${word.join('|')}|shell|(chart|hue)-[1-8])$)(${words})-`]: refused('This name begins with a word of LingXia\'s. Give it another, such as "warm-accent".'),
        [`^(?!(${known}|${word.join('|')}|accent|light|dark|shell)$)(?!(${words}|on)-)[a-z][a-z0-9]*(-[a-z0-9]+)*$`]: {
        description: host
          ? 'A color of your own, for lxapps that start from this file with "extends". The app\'s own window does not use it.'
          : 'A color of your own. Its classes are `bg-`, `text-`, `border-` and its name.',
        type: 'object', required: ['use'], anyOf: [{ required: ['light'] }, { required: ['dark'] }], additionalProperties: false,
        properties: sorted(own),
        errorMessage: 'Not a color of LingXia\'s. If it is your own, write { "light": "#2563eb", "use": "fill" }.',
        defaultSnippets: [{ label: 'light and use', body: { light: '#$1', use: '${2|text,graphic,fill|}' } }],
        },
      },
      additionalProperties: refused('Not the name of a color: lowercase words with dashes, such as brand-band.'),
    },
    font: steps('The fonts of text: files by their path from this one. A character is taken from the first file that has it, at last from the system\'s font. "system" is the platform\'s own.', {
      sans: face('Text; `font-sans`.'), serif: face('`font-serif`.'), mono: face('Code; `font-mono`.'),
    }),
    'text-size': steps('The sizes of text, each with the height of its line: "16/24". The colors of text are in `colors`.', Object.fromEntries(Object.keys(sizes).map(step => [step, {
      description: `\`text-${step}\`. LingXia’s is ${sizes[step]}/${heights[step]}. A size alone keeps the proportion.`,
      anyOf: [{ type: 'string', pattern: '^\\d+(\\.\\d+)?(/\\d+(\\.\\d+)?)?$', patternErrorMessage: SIZE, errorMessage: SIZE }, { type: 'number', exclusiveMinimum: 0, maximum: 1000, errorMessage: SIZE }],
      defaultSnippets: [{ label: `"${sizes[step]}/${heights[step]}"`, body: `\${1:${sizes[step]}}/\${2:${heights[step]}}` }],
    }])), 'Sizes of text by step, such as { "base": "16/24" }.'),
    radius: {
      description: 'How round corners are, in pixels: 0 is square, 10 LingXia’s, 24 the most. The number is the corner of buttons and fields; the others follow. Or single steps: { "lg": 12 }.',
      anyOf: [
        { type: 'number', minimum: 0, maximum: 24, errorMessage: RADIUS },
        { ...steps('Single corners, in pixels.', Object.fromEntries(Object.entries(corners).map(([step, use]) => [step, {
          description: `\`rounded-${step}\`${step === 'md' ? ' and `rounded`' : ''}: ${use}. LingXia’s is ${radii[step]}.`, type: 'number', minimum: 0, maximum: 16384,
        }]))), errorMessage: RADIUS },
      ],
      defaultSnippets: [{ label: '12', description: 'All corners', body: '^${1:12}' }, { label: '{ "lg": 12 }', description: 'Single steps', body: { lg: '^${1:12}' } }],
    },
    spacing: { description: 'One step of space, in pixels: `p-4` is four of them. LingXia’s is 4.', type: 'number', exclusiveMinimum: 0, maximum: 64, errorMessage: 'A number of pixels, more than 0.', defaultSnippets: [{ label: '4', body: '^${1:4}' }] },
    duration: steps('How long movement takes, in milliseconds.', Object.fromEntries(['fast', 'base', 'slow'].map(step => [step, {
      description: `\`duration-${step}\`. LingXia’s is ${times[step]}.`, type: 'number', minimum: 0, maximum: 10000, errorMessage: 'A number of milliseconds, such as 150.',
      defaultSnippets: [{ label: String(times[step]), body: `^\${1:${times[step]}}` }],
    }]))),
    ease: steps('How movement starts and ends, as in CSS: "ease-out" or "cubic-bezier(0, 0, 0.2, 1)".', Object.fromEntries(Object.entries({
      standard: 'what changes in place', enter: 'what comes in', exit: 'what leaves',
    }).map(([step, use]) => [step, {
      description: `\`ease-${step}\`: ${use}.`, type: 'string',
      pattern: '^(linear|ease|ease-in|ease-out|ease-in-out|cubic-bezier\\([^()]*\\))$', patternErrorMessage: 'As in CSS: "ease-out" or "cubic-bezier(0, 0, 0.2, 1)".',
    }]))),
    extends: { description: 'A theme file to start from, by its path from this one, such as "./brand.json". What this file writes wins.', type: 'string', pattern: '^\\.\\.?/', patternErrorMessage: 'A path from this file, such as "./brand.json".' },
    $schema: { description: 'Gives your editor this help.', type: 'string', defaultSnippets: [{ body: `${host ? '..' : '.'}/.lingxia/theme.schema.json` }] },
  });
  const list = { type: 'array', minItems: 1, maxItems: 8, errorMessage: LIST, items: ref('color') };
  return {
    $schema: 'http://json-schema.org/draft-07/schema#',
    title: host ? 'The theme of an app' : 'The theme of an lxapp',
    type: 'object', additionalProperties: false, errorMessage: 'A theme has no such key.', properties,
    definitions: {
      color: automatic(color(COLOR)),
      ownPaint: { ...color('Give a color of your own a CSS color.'), not: { enum: ['auto'] } },
      ground: automatic(looks('color', kept('light'), kept('dark'), NAMED.ground)),
      ink: automatic(looks('color', kept('light'), kept('dark'), NAMED.ink)),
      one: { anyOf: [auto, color(ONE), looks('color', made('light'), made('dark'), ONE)] },
      list: automatic(list),
      lists: { anyOf: [auto, list, looks('list', made('light'), made('dark'), LIST)] },
    },
  };
}

/** Logic takes the host file with the base fixed by the product. */
export function themeFileTypes(contract, pack) {
  const { properties, definitions } = themeFileSchema(contract, pack, true);
  const fields = Object.fromEntries(Object.entries(properties).filter(([key]) => !['extends', '$schema'].includes(key)));
  // Files are the product's to choose; a person may leave them.
  fields.font = {
    ...fields.font, description: 'The fonts of text. "system" leaves the product\'s font for the platform\'s.',
    properties: Object.fromEntries(Object.entries({ mono: 'Code; `font-mono`.', sans: 'Text; `font-sans`.', serif: '`font-serif`.' })
      .map(([slot, description]) => [slot, { description, enum: ['system'] }])),
  };
  const quote = name => `'${name}'`;
  const union = values => values.map(quote).join(' | ');
  const members = props => Object.entries(props).map(([name, field]) =>
    `  /** ${field.description} */\n  ${quote(name)}?: ${type(field).replaceAll('\n', '\n  ')};`).join('\n');
  function type(field) {
    if (field.allOf) return type(definitions[field.allOf[0].$ref.split('/').at(-1)]);
    if (field.enum) return union(field.enum);
    if (field === fields.accent || field === definitions.one) return 'ThemePaint | ThemeLooks<ThemePaint>';
    if (field === definitions.ground || field === definitions.ink) return "'auto' | ThemeLooks<ThemePaint>";
    if (field === definitions.lists) return 'ThemePaintList | ThemeLooks<ThemePaintList>';
    if (field.anyOf) return field.anyOf.map(type).join(' | ');
    if (field.type === 'array') return `readonly (${type(field.items)})[]`;
    if (field === fields.colors) return 'ThemeFileColors';
    if (field.type === 'object') return `{\n${members(field.properties)}\n}`;
    if (field.type === 'string' || field.type === 'number') return field.type;
    throw Error('unknown theme file field');
  }
  const { colors } = fields;
  const roles = contract.roles.map(role => role.name);
  const writable = roles.filter(name => name === 'accent' || Object.hasOwn(colors.properties, name) || /^(chart|hue)-[1-8]$/.test(name));
  const own = Object.values(colors.patternProperties).find(field => field.properties?.use).properties;
  const steps = (field, value) => `Record<${union(Object.keys(field.properties))}, ${value}>`;
  return `
/** A CSS color or LingXia's choice. */
export type ThemePaint = 'auto' | (string & {});

/** The colors of a chart or a set of hues, in order. */
export type ThemePaintList = 'auto' | readonly ThemePaint[];

/** A value in at least one look. */
export type ThemeLooks<T> = {
  /** The value in light. */
  light: T;
  /** The value in dark. */
  dark?: T;
} | {
  /** The value in light. */
  light?: T;
  /** The value in dark. */
  dark: T;
};

/** Complete settings in theme file units. Every text size includes its line height. */
export interface ThemeSettings {
  /** Whose font each face draws in. */
  font: ${steps(fields.font, "'product' | 'system'")};
  /** Size and line height as numbers without units, such as '15/22', in pixels. */
  'text-size': ${steps(fields['text-size'], 'string')};
  /** Corner radii in pixels. */
  radius: ${steps(fields.radius.anyOf[1], 'number')};
  /** Whether to draw glass as a plain fill. */
  glass: ${type(fields.glass)};
  /** One step of space in pixels. */
  spacing: ${type(fields.spacing)};
  /** Motion times in milliseconds. */
  duration: ${steps(fields.duration, 'number')};
  /** CSS timing functions. */
  ease: ${steps(fields.ease, 'string')};
}

/** Every role in a resolved host theme, including the computed colors. */
export type ThemeRole = ${union(roles)};

/** A color the file can change, including your own colors and labels. */
export type ThemeWritableColor = ${union(writable)} | (string & {});

/** A fixed CSS color for a color of your own. */
export type ThemeOwnPaint = \`#\${string}\` | \`\${string}(\${string})\` | 'transparent' | ${union(Object.keys(namedColors))};

/** A color of your own names its use and at least one look. */
export type ThemeOwnColor = ThemeLooks<ThemeOwnPaint> & {
  /** What the color is for. */
  use: ${type(own.use)};
  /** The grounds it appears on. */
  on?: ${type(own.on)};
};

/** The writable roles, lists and labels. */
export type ThemeFileRoles = {
${members(colors.properties)}
  /** Text on a fill of your own. */
  [label: \`on-\${string}\`]: ThemePaint | ThemeLooks<ThemePaint> | undefined;
};

/** Colors to change, including colors of your own. */
export type ThemeFileColors = ThemeFileRoles | (ThemeFileRoles & Record<string, ThemeOwnColor | undefined>);

/**
 * Changes over the product's theme in the format of themes/<id>.json.
 * Leave a color out and it stays the product's. Write "auto" and LingXia makes it, as if no
 * file named the color in that look. The usual rules for a color named only in the other
 * look apply, including for the accent. The six grounds (canvas, surface, surface-raised,
 * surface-sunken, surface-overlay, shell) then take a light tint of the accent.
 * With colors: { '*': 'auto' }, this applies to every built-in color under colors in both
 * looks except where you name it here. The accent and your own colors stay.
 */
export interface ThemeFile {
${members(fields)}
}
`;
}
