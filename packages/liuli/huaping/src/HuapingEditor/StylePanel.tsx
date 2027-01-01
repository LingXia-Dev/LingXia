import { type Child, type Color, type ElementHandle, type Local, cx, useElement, useId, useLocal, useRef } from '@lingxia/view';
import { Icon, type IconRef } from '@liulidesign/core/Icon';
import { IconButton } from '@liulidesign/core/IconButton';
import { Menu } from '@liulidesign/core/Menu';
import { Popover } from '@liulidesign/core/Popover';
import { SegmentedControl } from '@liulidesign/core/SegmentedControl';
import { Slider } from '@liulidesign/core/Slider';
import { TextInput } from '@liulidesign/core/TextInput';
import { shownColor } from '../draw/color';
import { type Style, newId } from '../edit/create';
import type { AlignTo } from '../edit/edit';
import { isTransparent } from '../geometry/outline';
import { huapingText } from '../i18n/text';
import { type HearField, useTyped } from '../internal/typed';
import { FILLS, FONT_SIZES, PAPERS, PEN_WIDTHS, STROKES, STROKE_WIDTHS } from '../schema/defaults';
import type { DrawingElement, VerticalAlign } from '../schema/types';
import { huapingEditorRecipe as r } from './HuapingEditor.recipe';
import { alignIcons, arrangeIcons, arrowIcons, cornerIcons, endHeadIcons, fillIcons, lineIcons, mixedHeadIcon, mixedIcon, roughnessIcons, sizeIcon, startHeadIcons, toolIcons, verticalIcons, widthIcons, dropperIcon } from './icons';

export type ArrowKind = 'straight' | 'curved' | 'elbow';

/** A style as shown: what the selection does not agree on is left out. */
export type ShownStyle = Partial<Style> & { readonly arrowKind?: ArrowKind; readonly verticalAlign?: VerticalAlign };

export interface StyleChange extends Partial<Style> {
  readonly arrowKind?: ArrowKind;
  readonly verticalAlign?: VerticalAlign;
}

/** Which rows a selection or a tool has a use for. */
export interface StyleRows {
  /** A line color: all but a picture. */
  readonly hasColor: boolean;
  readonly hasFill: boolean;
  readonly hasStroke: boolean;
  readonly hasCorners: boolean;
  readonly hasText: boolean;
  /** Words whose color is their own. */
  readonly hasTextColor?: boolean;
  /** Words whose lines line up to a side: a text of its own, or the label of a shape. */
  readonly hasAlign: boolean;
  /** Words with room above and below them, inside a shape. */
  readonly hasVertical?: boolean;
  readonly hasArrow: boolean;
  readonly isPen: boolean;
}

/** Lines several things up, or spaces them evenly. */
export interface Arrange {
  readonly align: (to: AlignTo) => void;
  readonly distribute?: (axis: 'x' | 'y') => void;
}

const SHAPES = ['rectangle', 'diamond', 'ellipse'] as const;
export type ShapeKind = (typeof SHAPES)[number];

/** The kind of the shapes picked, which can be changed; unset when they are not all of one. */
export interface ShapeChoice {
  readonly value: ShapeKind | undefined;
  readonly onChange: (type: ShapeKind) => void;
}

/** How large one thing is and how far it is turned, to be typed. */
export interface Measures {
  /** Absent for what has the size of its words. */
  readonly width?: number;
  readonly height?: number;
  /** In degrees; absent for several. */
  readonly angle?: number;
  readonly onChange: (name: 'width' | 'height' | 'angle', value: number) => void;
}

/** The colors that open from the keyboard. */
export type PaletteName = 'stroke' | 'fill' | 'text';

/** A part of the panel, for a board without room for all of it at once. */
export type StyleGroup = 'arrange' | 'shape' | 'color' | 'fill' | 'line' | 'arrow' | 'text';

/** `isMore` while a thumb is held: the changes of one drag are one step to undo. `step`: they are one with the others that have it. */
export type ChangeStyle = (change: StyleChange, isMore?: boolean, step?: string) => void;

export interface StylePanelProps {
  readonly value: ShownStyle;
  readonly rows: StyleRows;
  readonly isDark: boolean;
  /** Colors on the drawing, from `colorsIn`: those that are its own are offered beside the palette. */
  readonly used?: readonly string[];
  readonly arrange?: Arrange;
  readonly measures?: Measures;
  readonly shape?: ShapeChoice;
  /** Which palette is open: set it to open one with the focus on the chosen color; it is null again once closed. */
  readonly palette?: Local<PaletteName | null>;
  /** Takes the color from the drawing instead: the next press on it gives it. */
  readonly onTakeColor?: (name: PaletteName) => void;
  /** Only this part of it. */
  readonly group?: StyleGroup;
  /** Words are being typed, which a field for a color would end. @default false */
  readonly isTyping?: boolean;
  readonly onChange: ChangeStyle;
  readonly hear: HearField;
  /** The field somebody types in, for as long as they do. */
  readonly typedIn: { current: ElementHandle | null };
  readonly testId?: string;
}

function Row({ label, chosen, children }: { label: string; /** The choice in words, for a row of icons. */ chosen?: string; children: Child }) {
  return (
    <view className={r.style.row}>
      <view className={r.style.labelRow}>
        <text className={r.style.label}>{label}</text>
        {chosen && <text aria-hidden className={r.style.chosen}>{chosen}</text>}
      </view>
      {children}
    </view>
  );
}

/** `#rgb` or `#rrggbb`, with or without the hash, as the file stores it; null for anything else. */
function colorOf(typed: string): string | null {
  const digits = /^#?([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(typed.trim())?.[1].toLowerCase();
  if (!digits) return null;
  return `#${digits.length === 3 ? [...digits].map(digit => digit + digit).join('') : digits}`;
}

/** The format's own palette, each hue from light to dark; the grays end in the ink. */
const SHADES = {
  gray: ['#f8f9fa', '#e9ecef', '#ced4da', '#868e96', STROKES.ink],
  red: ['#fff5f5', '#ffc9c9', '#ff8787', '#fa5252', '#e03131'],
  orange: ['#fff4e6', '#ffd8a8', '#ffa94d', '#fd7e14', '#e8590c'],
  yellow: ['#fff9db', '#ffec99', '#ffd43b', '#fab005', '#f08c00'],
  green: ['#ebfbee', '#b2f2bb', '#69db7c', '#40c057', '#2f9e44'],
  teal: ['#e3fafc', '#99e9f2', '#3bc9db', '#15aabf', '#0c8599'],
  blue: ['#e7f5ff', '#a5d8ff', '#4dabf7', '#228be6', '#1971c2'],
  violet: ['#f3f0ff', '#d0bfff', '#9775fa', '#7950f2', '#6741d9'],
} as const;
const HUES = Object.keys(SHADES) as (keyof typeof SHADES)[];
/** A row for each shade, the lightest first, a column for each hue. */
const ROWS = [0, 1, 2, 3, 4].map(at => HUES.map(hue => ({ color: SHADES[hue][at] as string, hue, shade: at + 1 })));
const PALETTE = ROWS.flat();
/** What the panel or the palette offers anyway. */
const KNOWN: ReadonlySet<string> = new Set([...PALETTE.map(({ color }) => color), ...Object.values(STROKES), ...Object.values(FILLS)]);
const MOST_USED = 16;

/** The colors on a drawing, first used first; transparent is none. */
export function colorsIn(elements: readonly DrawingElement[]): string[] {
  const colors = new Set<string>();
  let [ink, fill] = ['', ''];
  for (const { isDeleted, strokeColor, backgroundColor } of elements) {
    if (isDeleted) continue;
    // Neighbors are mostly alike.
    if (strokeColor !== ink) colors.add((ink = strokeColor).toLowerCase());
    if (backgroundColor !== fill) colors.add((fill = backgroundColor).toLowerCase());
  }
  // A file may name them: what is chosen here is written, in hex.
  return [...new Set([...colors].map(color => shownColor(color, false)))].filter(color => !isTransparent(color));
}

const NAMES = new Map<string, string>(Object.entries({ ...STROKES, ...FILLS }).map(([name, color]) => [color, name]));
function nameOf(color: string): string {
  const value = color.toLowerCase();
  const name = NAMES.get(value);
  if (name) return huapingText('@huaping.color', { color: name });
  const paper = Object.entries(PAPERS).find(([, code]) => code === value);
  if (paper) return huapingText('@huaping.paperColor', { color: paper[0] });
  const known = PALETTE.find(each => each.color === value);
  return known ? huapingText('@huaping.colorShade', { hue: known.hue, shade: known.shade }) : huapingText('@huaping.colorCode', { code: color });
}

interface SwatchProps {
  readonly color: string;
  readonly label: string;
  readonly isChosen: boolean;
  readonly isDark: boolean;
  /** In the palette the arrows go up and down too, and Enter picks. */
  readonly isCell?: boolean;
  readonly onChange: (color: string) => void;
  readonly testId?: string;
}

function Swatch({ color, label, isChosen, isDark, isCell = false, onChange, testId }: SwatchProps) {
  return (
    <button {...(isCell ? { role: 'gridcell', 'aria-selected': isChosen } : { role: 'radio', 'aria-checked': isChosen })} aria-label={label} keepFocus data-testid={testId} className={cx(r.swatch.base, isChosen && r.swatch.chosen)} onClick={() => onChange(color)}>
      {isTransparent(color) ? <view className={r.swatch.none} /> : <view className={r.swatch.chip} style={{ backgroundColor: shownColor(color, isDark) as Color }} />}
    </button>
  );
}

interface ColorProps {
  readonly value: string | undefined;
  readonly isDark: boolean;
  readonly onChange: (color: string, step?: string) => void;
  readonly testId?: string;
}

/** Every shade, the drawing's own colors, and a field for any other. */
function Palette({ value, used, isDark, onChange, onTake, hear, testId }: ColorProps & { readonly used: readonly string[]; readonly onTake?: () => void; readonly hear: HearField }) {
  const written = value === undefined || isTransparent(value) ? '' : value;
  /** The letters while somebody types; otherwise the field says what the drawing does. */
  const code = useLocal<string | null>(null);
  const step = useRef('');
  const leave = () => {
    code.set(null);
    hear('color', null);
  };
  const pick = (color: string) => {
    leave();
    onChange(color);
  };
  const isNew = (letters: string) => ![null, written].includes(colorOf(letters));
  const take = (letters: string) => {
    if (isNew(letters)) onChange(colorOf(letters)!, step.current);
    return true;
  };
  const end = (letters: string) => {
    leave();
    return take(letters);
  };
  const typed = useTyped(hear, 'color', { isChanged: isNew, take, end }, letters => {
    if (code.value === null) step.current = newId();
    code.set(letters);
  });
  const done = () => { if (code.value !== null) end(code.value); };
  const own = used.filter(color => !KNOWN.has(color)).slice(0, MOST_USED);
  const swatch = (color: string, label: string, id: string, isCell = false) => <Swatch key={color} isCell={isCell} color={color} label={label} isChosen={color === value?.toLowerCase()} isDark={isDark} onChange={pick} testId={testId && `${testId}-${id}`} />;
  return (
    <>
      <view role="grid" aria-label={huapingText('@huaping.allColors')} className={r.swatches.palette}>
        {ROWS.map((row, i) => <view key={String(i)} role="row" className={r.swatches.paletteRow}>{row.map(({ color, hue, shade }) => swatch(color, nameOf(color), `${hue}-${shade}`, true))}</view>)}
      </view>
      {own.length > 0 && (
        <view className={r.style.row}>
          <text className={r.swatches.label}>{huapingText('@huaping.usedColors')}</text>
          <view role="radiogroup" aria-label={huapingText('@huaping.usedColors')} className={r.swatches.used}>{own.map((color, i) => swatch(color, nameOf(color), `used-${i + 1}`))}</view>
        </view>
      )}
      <view className={r.swatches.other}>
        <view className={r.swatches.code}><TextInput label={huapingText('@huaping.customColor')} size="sm" value={code.value ?? written} {...typed} placeholder={huapingText('@huaping.customColorExample')} autoCapitalize="none" spellCheck={false} enterKeyHint="done" maxLength={9} onSubmit={done} onBlur={done} data-testid={testId && `${testId}-code`} /></view>
        {onTake && <IconButton size="sm" variant="ghost" icon={dropperIcon} label={huapingText('@huaping.takeColor')} onClick={onTake} data-testid={testId && `${testId}-take`} />}
      </view>
    </>
  );
}

function Swatches({ hasMore = true, label, colors, value, used = [], isDark, isOpen, onOpenChange, onChange, onTake, hear, testId }: ColorProps & { readonly onTake?: () => void; /** Opens every shade. @default true */ readonly hasMore?: boolean; readonly hear: HearField; readonly label: string; readonly isOpen: boolean; readonly onOpenChange: (isOpen: boolean) => void; readonly colors: Readonly<Record<string, string>>; readonly used?: readonly string[] }) {
  const plus = useId();
  const isOther = value !== undefined && !Object.values(colors).includes(value.toLowerCase());
  const swatch = (color: string, name: string, title: string) => <Swatch key={name} color={color} label={title} isChosen={color === value?.toLowerCase()} isDark={isDark} onChange={onChange} testId={testId && `${testId}-${name}`} />;
  return (
    <Row label={label} chosen={value === undefined ? huapingText('@huaping.mixed') : undefined}>
      <view role="radiogroup" aria-label={label} className={r.swatches.base}>
        {Object.entries(colors).map(([name, color]) => swatch(color, name, nameOf(color)))}
        {isOther && swatch(value.toLowerCase(), 'other', nameOf(value))}
        {hasMore && <view id={plus}><IconButton size="sm" variant="ghost" icon="add" label={huapingText('@huaping.moreColors')} onClick={() => onOpenChange(true)} data-testid={testId && `${testId}-more`} /></view>}
        {/* Against the button's id, not around it: opened by a key, a panel has no trigger to stand beside. */}
        {hasMore && <Popover label={huapingText('@huaping.moreColors')} anchor={plus} open={isOpen} onOpenChange={onOpenChange} placement="end" alignment="start" panelClassName={r.swatches.panel} content={<Palette value={value} used={used} isDark={isDark} onChange={onChange} onTake={onTake} hear={hear} testId={testId} />} />}
      </view>
    </Row>
  );
}

function Choice<V extends string>({ label, value, items, onChange }: { label: string; /** Empty for a value that is none of these, unset when the selection does not agree. */ value: V | '' | undefined; items: readonly { value: V; label: string; icon?: IconRef }[]; onChange: (value: V) => void }) {
  return (
    <Row label={label} chosen={value === undefined ? huapingText('@huaping.mixed') : items.some(({ icon }) => icon) ? items.find(item => item.value === value)?.label : undefined}>
      <SegmentedControl<V>
        label={label}
        size="sm"
        keepFocus
        value={(value ?? '') as V}
        onChange={onChange}
        items={items.map(({ icon, ...item }) => (icon ? { ...item, icon, labelHidden: true as const } : item))}
      />
    </Row>
  );
}

const inWords = <V extends string>(value: V | undefined, name: (value: V) => string) => (value === undefined ? huapingText('@huaping.mixed') : name(value));
const alignName = (align: 'left' | 'center' | 'right') => huapingText('@huaping.textAlignName', { align });
const verticalName = (align: VerticalAlign) => huapingText('@huaping.verticalAlignName', { align });

/** Where words stand in their shape: across and up and down, side by side. */
function Placed({ style, onChange }: { style: ShownStyle; onChange: (change: StyleChange) => void }) {
  const label = huapingText('@huaping.textAlign');
  const pick = <V extends string>(name: string, value: V | undefined, items: readonly { value: V; label: string; icon: IconRef }[], pickOne: (value: V) => void) => (
    <view className={r.style.half}>
      <SegmentedControl<V> label={name} size="sm" keepFocus value={(value ?? '') as V} onChange={pickOne} items={items.map(item => ({ ...item, labelHidden: true as const }))} />
    </view>
  );
  return (
    <Row label={label} chosen={`${inWords(style.textAlign, alignName)} · ${inWords(style.verticalAlign, verticalName)}`}>
      <view className={r.style.pair}>
        {pick(label, style.textAlign, (['left', 'center', 'right'] as const).map(value => ({ value, label: alignName(value), icon: alignIcons[value] })), textAlign => onChange({ textAlign }))}
        {pick(huapingText('@huaping.verticalAlign'), style.verticalAlign, (['top', 'middle', 'bottom'] as const).map(value => ({ value, label: verticalName(value), icon: verticalIcons[value] })), verticalAlign => onChange({ verticalAlign }))}
      </view>
    </Row>
  );
}

/** Its name and three icons on one line. */
function ShapeRow({ value, onChange }: ShapeChoice) {
  const label = huapingText('@huaping.shape');
  return (
    <view className={r.style.line}>
      <text aria-hidden className={r.style.label}>{label}</text>
      <SegmentedControl<ShapeKind> label={label} size="sm" width="content" keepFocus value={(value ?? '') as ShapeKind} onChange={onChange} items={SHAPES.map(type => ({ value: type, label: huapingText('@huaping.element', { type }), icon: toolIcons[type], labelHidden: true as const }))} />
    </view>
  );
}

const HEADS = ['none', 'arrow', 'triangle', 'circle', 'bar', 'diamond', 'triangle_outline', 'circle_outline', 'diamond_outline'] as const;
/** For diagrams of data, behind a row of their own. */
const DATA_HEADS = ['cardinality_one', 'cardinality_many', 'cardinality_exactly_one', 'cardinality_one_or_many', 'cardinality_zero_or_one', 'cardinality_zero_or_many'] as const;
const ALL_HEADS = [...HEADS, ...DATA_HEADS] as const;

const names = <V extends string>(values: readonly V[], word: (value: V) => string, icons?: Readonly<Record<string, IconRef>>) => values.map(value => ({ value, label: word(value), ...(icons ? { icon: icons[value] } : {}) }));

const ALIGNS = ['left', 'center', 'right', 'top', 'middle', 'bottom'] as const;

function ArrangeRow({ align, distribute, testId }: Arrange & { testId?: string }) {
  return (
    <Row label={huapingText('@huaping.arrange')}>
      <view className={r.style.icons}>
        {ALIGNS.map(to => <IconButton key={to} size="sm" variant="ghost" keepFocus icon={arrangeIcons[to]} label={huapingText('@huaping.alignTo', { to })} onClick={() => align(to)} data-testid={testId && `${testId}-align-${to}`} />)}
        {distribute && (['x', 'y'] as const).map(axis => <IconButton key={axis} size="sm" variant="ghost" keepFocus icon={arrangeIcons[axis]} label={huapingText('@huaping.distribute', { axis })} onClick={() => distribute(axis)} data-testid={testId && `${testId}-distribute-${axis}`} />)}
      </view>
    </Row>
  );
}

const UNITS = { width: { prefix: 'W', most: 20_000 }, height: { prefix: 'H', most: 20_000 }, angle: { suffix: '°', most: 360 } } as const;

type Typing = Pick<StylePanelProps, 'hear' | 'typedIn'>;

function Measure({ name, value, onChange, hear, typedIn, testId }: { name: 'width' | 'height' | 'angle'; value: number; onChange: Measures['onChange']; testId?: string } & Typing) {
  const field = useElement();
  const { most, ...unit } = UNITS[name];
  const letters = useLocal<string | null>(null);
  const read = (typed: string) => {
    const number = Number(typed.trim().replace(',', '.'));
    if (!typed.trim() || !Number.isFinite(number)) return null;
    return name === 'angle' ? ((number % 360) + 360) % 360 : number >= 1 ? Math.min(number, most) : null;
  };
  const isNew = (typed: string) => ![null, value].includes(read(typed));
  const take = (typed: string) => {
    if (isNew(typed)) onChange(name, read(typed)!);
    return true;
  };
  const end = (typed: string) => {
    letters.set(null);
    hear('measure', null);
    return take(typed);
  };
  const typed = useTyped(hear, 'measure', { isChanged: isNew, take, end }, next => letters.set(next));
  const done = () => { if (letters.value !== null) end(letters.value); };
  const left = () => { if (typedIn.current === field) typedIn.current = null; done(); };
  return <view className={r.style.half}><TextInput ref={field} controlClassName={r.style.measure} onFocus={() => { typedIn.current = field; }} label={huapingText('@huaping.measure', { name })} labelHidden size="sm" {...unit} value={letters.value ?? String(value)} {...typed} inputMode="decimal" enterKeyHint="done" maxLength={8} onSubmit={done} onBlur={left} data-testid={testId && `${testId}-${name}`} /></view>;
}

function MeasuresRow({ width, height, angle, onChange, hear, typedIn, testId }: Measures & Typing & { testId?: string }) {
  return (
    <Row label={huapingText('@huaping.measures')}>
      <view className={r.style.pair}>
        {width !== undefined && <Measure key="width" name="width" value={width} onChange={onChange} hear={hear} typedIn={typedIn} testId={testId} />}
        {height !== undefined && <Measure key="height" name="height" value={height} onChange={onChange} hear={hear} typedIn={typedIn} testId={testId} />}
        {angle !== undefined && <Measure key="angle" name="angle" value={angle} onChange={onChange} hear={hear} typedIn={typedIn} testId={testId} />}
      </view>
    </Row>
  );
}

const WIDTHS = ['thin', 'bold', 'extra'] as const;
const SIZES = ['small', 'medium', 'large', 'huge'] as const;
const LOOKS = ['neat', 'sketched', 'loose'] as const;
/** The name of a value by its place, empty for one between them, nothing where the selection differs. */
const named = <N extends string>(names: readonly N[], values: readonly number[], value: number | undefined): N | '' | undefined => (value === undefined ? undefined : names[values.indexOf(value)] ?? '');

const headOf = (style: ShownStyle, field: 'startArrowhead' | 'endArrowhead') => (style[field] === undefined ? undefined : ALL_HEADS.find(head => (head === 'none' ? null : head) === style[field]) ?? 'other');

/** Both ends of an arrow on one line, each a button that shows what is there. */
function Ends({ style, onChange, testId }: { style: ShownStyle; onChange: (change: StyleChange) => void; testId?: string }) {
  return (
    <view className={r.style.ends}>
      {([['startHead', 'startArrowhead', startHeadIcons], ['endHead', 'endArrowhead', endHeadIcons]] as const).map(([name, field, icons]) => {
        const label = huapingText(`@huaping.${name}`);
        const now = headOf(style, field);
        const value = now === undefined ? huapingText('@huaping.mixed') : huapingText('@huaping.headName', { head: now });
        const item = (head: (typeof ALL_HEADS)[number]) => ({ type: 'checkbox', id: head, label: huapingText('@huaping.headName', { head }), icon: icons[head], value: head === now, keepOpen: false, onChange: () => onChange({ [field]: head === 'none' ? null : head }), ...(testId ? { 'data-testid': `${testId}-${name}-${head}` } : {}) }) as const;
        return (
          <view key={field} className={r.style.end}>
            <text aria-hidden className={r.style.label}>{label}</text>
            <Menu
              label={label}
              size="sm"
              alignment="end"
              items={[...HEADS.map(item), { type: 'divider' }, { id: 'data', label: huapingText('@huaping.moreHeads'), items: DATA_HEADS.map(item), ...(testId ? { 'data-testid': `${testId}-${name}-data` } : {}) }]}
            >
              <IconButton size="sm" variant="secondary" keepFocus icon={now === undefined ? mixedHeadIcon : icons[now] ?? icons.arrow} label={huapingText('@huaping.styleValue', { name: label, value })} data-testid={testId && `${testId}-${name}`} />
            </Menu>
          </view>
        );
      })}
    </view>
  );
}

/** Whether the rows behind More were open last, for as long as the page lives. */
let wasMoreOpen = false;

/** What is chosen every day first; the rest behind More. A `group` shows all of its own rows. */
export function StylePanel({ value: style, rows, isDark, used, arrange, measures, shape, palette, group, isTyping = false, onChange, onTakeColor, hear, typedIn, testId }: StylePanelProps) {
  const own = useLocal<PaletteName | null>(null);
  const open = palette ?? own;
  const opening = (name: PaletteName) => ({ isOpen: open.value === name, onOpenChange: (isOpen: boolean) => open.set(isOpen ? name : null), onTake: onTakeColor && (() => onTakeColor(name)) });
  const isMore = useLocal(wasMoreOpen);
  const widths: readonly number[] = rows.isPen ? PEN_WIDTHS : STROKE_WIDTHS;
  const has = (each: StyleGroup) => group === undefined || group === each;
  // On what is mostly words, a text or a note, their look is an everyday matter.
  const isWordy = rows.hasText && !rows.hasStroke;
  const opacity = has('color') && (
    <Row key="opacity" label={huapingText('@huaping.opacity')} chosen={style.opacity === undefined ? huapingText('@huaping.mixed') : huapingText('@huaping.zoomLevel', { percent: style.opacity })}>
      <Slider label={huapingText('@huaping.opacity')} labelHidden size="sm" min={10} max={100} step={10} value={style.opacity ?? 100} onChange={next => onChange({ opacity: next }, true)} onChangeEnd={next => onChange({ opacity: next })} data-testid={testId && `${testId}-opacity`} />
    </Row>
  );
  const fillStyle = rows.hasFill && has('fill') && style.backgroundColor !== 'transparent' && (
    <Choice key="fillStyle" label={huapingText('@huaping.fillStyle')} value={style.fillStyle} items={names(['solid', 'hachure', 'cross-hatch', 'zigzag'] as const, value => huapingText('@huaping.fillStyleName', { style: value }), fillIcons)} onChange={next => onChange({ fillStyle: next })} />
  );
  const roughness = rows.hasStroke && has('line') && (
    <Choice key="roughness" label={huapingText('@huaping.roughness')} value={named(LOOKS, [0, 1, 2], style.roughness)} items={names(LOOKS, level => huapingText('@huaping.roughnessName', { level }), roughnessIcons)} onChange={level => onChange({ roughness: LOOKS.indexOf(level) })} />
  );
  const corners = rows.hasCorners && has('line') && (
    <Choice key="corners" label={huapingText('@huaping.corners')} value={style.rounded === undefined ? undefined : style.rounded ? 'round' : 'sharp'} items={names(['sharp', 'round'] as const, kind => huapingText('@huaping.cornersName', { kind }), cornerIcons)} onChange={kind => onChange({ rounded: kind === 'round' })} />
  );
  const lettering = rows.hasText && has('text') && [
    rows.hasTextColor && <Swatches key="textColor" {...opening('text')} hasMore={!isTyping} label={huapingText('@huaping.textColor')} colors={STROKES} value={style.textColor} used={used} isDark={isDark} onChange={(textColor, step) => onChange({ textColor }, false, step)} hear={hear} testId={testId && `${testId}-text`} />,
    <Choice key="font" label={huapingText('@huaping.font')} value={style.fontFamily} items={names(['hand', 'sans', 'code'] as const, font => huapingText('@huaping.fontName', { font }))} onChange={fontFamily => onChange({ fontFamily })} />,
    <Choice key="fontSize" label={huapingText('@huaping.fontSize')} value={named(SIZES, FONT_SIZES, style.fontSize)} items={SIZES.map(value => ({ value, label: huapingText('@huaping.fontSizeName', { size: value }) }))} onChange={value => onChange({ fontSize: FONT_SIZES[SIZES.indexOf(value)] })} />,
    rows.hasVertical
      ? <Placed key="placed" style={style} onChange={onChange} />
      : rows.hasAlign && (
        <Choice key="textAlign" label={huapingText('@huaping.textAlign')} value={style.textAlign} items={names(['left', 'center', 'right'] as const, alignName, alignIcons)} onChange={textAlign => onChange({ textAlign })} />
      ),
  ];
  const measured = measures && has('arrange') && <MeasuresRow key="measures" {...measures} hear={hear} typedIn={typedIn} testId={testId} />;
  const rest = [fillStyle, roughness, corners, !isWordy && lettering, opacity, measured];
  // One row more is no reason for a button.
  const hasMore = group === undefined && rest.filter(Boolean).length > 1;
  return (
    <view className={r.style.base} data-testid={testId}>
      {arrange && has('arrange') && <ArrangeRow {...arrange} testId={testId} />}
      {shape && has('shape') && <ShapeRow {...shape} />}
      {rows.hasColor && has('color') && <Swatches {...opening('stroke')} label={huapingText(rows.hasFill ? '@huaping.stroke' : '@huaping.lineColor')} colors={STROKES} value={style.strokeColor} used={used} isDark={isDark} onChange={(strokeColor, step) => onChange({ strokeColor }, false, step)} hear={hear} testId={testId && `${testId}-stroke`} />}
      {rows.hasFill && has('fill') && <Swatches {...opening('fill')} label={huapingText('@huaping.fill')} colors={FILLS} value={style.backgroundColor} used={used} isDark={isDark} onChange={(backgroundColor, step) => onChange({ backgroundColor }, false, step)} hear={hear} testId={testId && `${testId}-fill`} />}
      {isWordy && lettering}
      {(rows.hasStroke || rows.isPen) && has('line') && (
        <Choice label={huapingText('@huaping.width')} value={named(WIDTHS, widths, style.strokeWidth)} items={names(WIDTHS, value => huapingText('@huaping.widthName', { width: value }), widthIcons)} onChange={value => onChange({ strokeWidth: widths[WIDTHS.indexOf(value)] })} />
      )}
      {rows.hasStroke && has('line') && (
        <Choice label={huapingText('@huaping.line')} value={style.strokeStyle} items={names(['solid', 'dashed', 'dotted'] as const, value => huapingText('@huaping.lineName', { style: value }), lineIcons)} onChange={strokeStyle => onChange({ strokeStyle })} />
      )}
      {rows.hasArrow && has('arrow') && (
        <Choice label={huapingText('@huaping.arrowKind')} value={style.arrowKind} items={names(['straight', 'curved', 'elbow'] as const, kind => huapingText('@huaping.arrowKindName', { kind }), arrowIcons)} onChange={arrowKind => onChange({ arrowKind })} />
      )}
      {rows.hasArrow && has('arrow') && <Ends style={style} onChange={onChange} testId={testId} />}
      {hasMore && (
        <button aria-expanded={isMore.value} keepFocus data-testid={testId && `${testId}-more`} className={r.style.more} onClick={() => { wasMoreOpen = !isMore.value; isMore.set(wasMoreOpen); }}>
          <text className={r.style.label}>{huapingText('@huaping.more')}</text>
          <Icon name="chevron-down" size="sm" className={cx(r.style.chevron, isMore.value && r.style.chevronOpen)} />
        </button>
      )}
      {(!hasMore || isMore.value) && rest}
    </view>
  );
}

/** The panel's parts behind a button each, down the side of a board too narrow to give the panel a place of its own. */
export function StyleRail({ height, palette, ...panel }: Omit<StylePanelProps, 'group'> & { readonly height: number }) {
  const { value: style, rows, isDark, arrange, measures, shape, testId } = panel;
  const own = useLocal<PaletteName | null>(null);
  const open = palette ?? own;
  const id = useId();
  const paint = (color: string) => ({ backgroundColor: shownColor(color, isDark) as Color });
  const mixed = <Icon icon={mixedIcon} className={r.side.mixed} />;
  const line = style.strokeColor === undefined ? mixed : isTransparent(style.strokeColor) ? <view className={r.swatch.none} /> : <view className={r.side.ring} style={paint(style.strokeColor)}><view className={r.side.hole} /></view>;
  const fill = style.backgroundColor === undefined ? mixed : isTransparent(style.backgroundColor) ? <view className={r.swatch.none} /> : <view className={r.side.chip} style={paint(style.backgroundColor)} />;
  const isMixed = { color: style.strokeColor === undefined, fill: style.backgroundColor === undefined } as Partial<Record<StyleGroup, boolean>>;
  const groups: readonly (readonly [StyleGroup, boolean, IconRef | null, Child])[] = [
    ['arrange', Boolean(arrange ?? measures), arrange ? arrangeIcons.left : sizeIcon, null],
    ['shape', Boolean(shape), toolIcons[shape?.value ?? 'rectangle'], null],
    ['color', rows.hasColor, null, line],
    ['fill', rows.hasFill, null, fill],
    ['line', rows.hasStroke || rows.isPen, lineIcons[style.strokeStyle ?? 'solid'], null],
    ['arrow', rows.hasArrow, arrowIcons[style.arrowKind ?? 'straight'], null],
    ['text', rows.hasText, toolIcons.text, null],
  ];
  return (
    <view role="group" aria-label={huapingText('@huaping.style')} className={r.side.rail} data-testid={testId && `${testId}-rail`}>
      {groups.filter(([, isThere]) => isThere).map(([group, , icon, chip]) => {
        const name = huapingText('@huaping.styleGroup', { group });
        const label = isMixed[group] ? huapingText('@huaping.styleValue', { name, value: huapingText('@huaping.mixed') }) : name;
        const button = testId && `${testId}-${group}`;
        const shared = { label: name, placement: 'end', alignment: 'start', panelClassName: r.style.popover, content: <scroll className={r.style.scroll} style={{ maxHeight: height }}><StylePanel {...panel} group={group} /></scroll> } as const;
        if (icon) return <Popover key={group} {...shared}><IconButton label={label} icon={icon} variant="ghost" keepFocus data-testid={button} /></Popover>;
        // The colors open from a key too, so these two stand against their button by its id.
        const color = group === 'fill' ? 'fill' : 'stroke';
        const isOpen = open.value === color;
        return (
          <view key={group}>
            <button id={`${id}-${color}`} aria-label={label} aria-expanded={isOpen} keepFocus className={r.side.color} onClick={() => open.set(color)} data-testid={button}>{chip}</button>
            <Popover {...shared} anchor={`${id}-${color}`} open={isOpen} onOpenChange={next => open.set(next ? color : null)} />
          </view>
        );
      })}
    </view>
  );
}
