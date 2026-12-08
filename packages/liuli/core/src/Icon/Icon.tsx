import { createContext, cx, useContext, type VectorPath, type JSX } from '@lingxia/view';
import type { IconDefinition, IconSet } from './definition';
import { iconRecipe as r } from './Icon.recipe';
import type { IconName } from './names';
import { lucide } from './set';
import { dataOf } from '../internal/data';

export type { IconDefinition, IconSet } from './definition';
export { iconNames, iconKeywords, type IconName } from './names';

const fillable = ['heart', 'star', 'bookmark', 'folder', 'message', 'cloud', 'notifications', 'shield'] as const;
/** A closed shape of the set, filled in its colour: for the chosen tab, a starred item. */
export type FilledIconName = `${(typeof fillable)[number]}-filled`;

/** An icon prop's value: a name from the set in use, filled or not, or a definition drawn as given, as `Icon` takes in `name` or `icon`. */
export type IconRef = IconName | FilledIconName | IconDefinition;

export type IconSize = 'sm' | 'md' | 'lg' | 'inline';

export type IconSource =
  | {
      /** The icon by what it means: `close`, `search`, `chevron-end`, or a closed shape filled: `star-filled`. The set in use decides how it is drawn. */
      name: IconName | FilledIconName;
      icon?: never;
    }
  | {
      name?: never;
      /** An icon of the app's own, or one module from a set, drawn as given whatever set is in use. */
      icon: IconDefinition;
    };

export type IconProps = IconSource & {
  /** 16, 20 or 24 points; `inline` follows the text around it, 20 beside body text and growing with a heading. @default 'md' */
  size?: IconSize;
  /** What the icon says, when nothing beside it does. Without it the icon is decoration and is not read. */
  label?: string;
  className?: string;
  'data-testid'?: string;
};

const grid = [0, 0, 24, 24] as const;
// One 1.5 pt stroke at every size, as a set drawn for each size would have.
const stroke = { fill: 'none', stroke: 'currentColor', strokeWidth: 1.5, vectorEffect: 'non-scaling-stroke', strokeLinecap: 'round', strokeLinejoin: 'round' } as const;
// A weight in grid units grows with the icon.
const { vectorEffect: _held, ...scaled } = stroke;

export const iconGrid = grid;

// A definition's paths, made once per stroke weight (0 for the held stroke): icons repeat on a page and are redrawn with it.
const drawn = new WeakMap<IconDefinition, Map<number, VectorPath[]>>();

/**
 * An icon's paths on the 24-unit grid, stroked in the current colour at 1.5 pt whatever its size. `weight` is a
 * stroke in grid units that grows with the icon instead, for a mark that must stay solid when small (a tick).
 */
export function iconPaths(icon: IconDefinition, weight?: number): VectorPath[] {
  let weights = drawn.get(icon);
  if (!weights) drawn.set(icon, (weights = new Map()));
  let paths = weights.get(weight ?? 0);
  if (!paths) {
    const own = weight === undefined ? stroke : { ...scaled, strokeWidth: weight };
    weights.set(weight ?? 0, (paths = icon.paths.map(path => (typeof path === 'string' ? { d: path, ...own } : path))));
  }
  return paths;
}

const filled = new WeakMap<IconDefinition, IconDefinition>();
/** A closed shape's definition with its outline filled in the same colour. */
function fill(icon: IconDefinition): IconDefinition {
  let shape = filled.get(icon);
  if (!shape) filled.set(icon, (shape = { ...icon, paths: icon.paths.map(path => (typeof path === 'string' ? { d: path, ...stroke, fill: 'currentColor' } : path)) }));
  return shape;
}

const Icons = createContext<Partial<IconSet>>(lucide);

/** The icon a name draws in the set in use; a name the set leaves out comes from the default set, so a name never draws blank. */
export function useIcon(name: IconName): IconDefinition {
  return useContext(Icons)[name] ?? lucide[name];
}

/** What an icon prop draws: a name from the set in use, filled when it ends in `-filled`, or a definition as given. */
export function useIconRef(ref: IconRef): IconDefinition {
  const set = useContext(Icons);
  if (typeof ref !== 'string') return ref;
  if (ref.endsWith('-filled')) {
    const base = ref.slice(0, -'-filled'.length) as (typeof fillable)[number];
    if (!(fillable as readonly string[]).includes(base)) throw Error(`Icon: ${ref} is not a shape that fills; filled icons: ${fillable.map(name => `${name}-filled`).join(', ')}`);
    return fill(set[base] ?? lucide[base]);
  }
  return set[ref as IconName] ?? lucide[ref as IconName];
}

/** One icon from the set in use, in the colour of the text around it. */
export function Icon(props: IconProps) {
  const { size = 'md', label, className, 'data-testid': testId } = props;
  const named = useIconRef(props.name ?? 'close');
  const icon = props.icon ?? named;
  const mirrored = icon.rtlMirrored && r.glyph.mirrored;
  if (label === undefined)
    return <vector aria-hidden data-testid={testId} {...dataOf(props)} paths={iconPaths(icon)} viewBox={grid} className={cx(r.glyph.base, r.glyph.size[size], mirrored, className)} />;
  return (
    <view role="img" aria-label={label} data-testid={testId} {...dataOf(props)} className={cx(r.box.base, r.box.size[size], className)}>
      <vector aria-hidden paths={iconPaths(icon)} viewBox={grid} className={cx(r.glyph.base, r.glyph.size[size], mirrored)} />
    </view>
  );
}

export interface IconSetProviderProps {
  /** The icons to draw for the names they cover; the rest stay as the default set draws them. */
  icons: Partial<IconSet>;
  /** One element; every Liuli component inside it draws from `icons`. */
  children: JSX.Element;
}

/** Changes how icons are drawn inside it: a theme's own set, or one icon swapped. */
export function IconSetProvider({ icons, children }: IconSetProviderProps) {
  return <Icons.Provider value={icons}>{children}</Icons.Provider>;
}
