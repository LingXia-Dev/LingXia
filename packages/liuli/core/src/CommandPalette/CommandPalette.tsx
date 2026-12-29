import { cx, keyCaps, reveal, useEnv, useId, useKeyCommand, useLocal, useRef, type Child, type KeyCommandName, type JSX, type EditorKeys } from '@lingxia/view';
import { liuliText } from '../i18n/text';
import type { IconDefinition, IconRef } from '../Icon/Icon';
import { Glyph } from '../internal/Glyph';
import { SpinnerMark } from '../internal/spinner';
import { Kbd } from '../Kbd/Kbd';
import { commandPaletteRecipe as r } from './CommandPalette.recipe';
import { dataOf } from '../internal/data';

export interface CommandItem {
  /** What `onSelect` carries, and `<testid>-<id>` on its row. Unique in the palette. */
  id: string;
  label: string;
  /** A second line: where it leads, what it changes. */
  description?: string;
  /** At the start: an icon by name or definition, or a node in its place, an avatar or a file's thumbnail. Not read; the label names the row. */
  icon?: IconRef | JSX.Element;
  /** Other words it is found by, not shown: "remove" and "trash" for "Delete". A match here ranks after every match on a label. */
  keywords?: readonly string[];
  /**
   * Its keyboard shortcut, `Mod` being ⌘ on Apple and Ctrl elsewhere: pressing it runs the row whether or not the
   * palette is open. Drawn as key caps at the end of the row and read after the label; left out on a phone.
   */
  shortcut?: KeyCommandName;
  /**
   * At the end of the row, before the shortcut, read after the label: quiet text, a kind or a count; or a node,
   * a Badge, with the words it is read as.
   */
  endContent?: string | { content: Child; label: string };
  /** @default false */
  disabled?: boolean;
}

// A name or a definition draws the icon; anything else is a node in its place.
const isIcon = (icon: IconRef | JSX.Element): icon is IconRef => typeof icon === 'string' || Array.isArray((icon as Partial<IconDefinition>).paths);

export interface CommandGroup {
  /** The group\'s heading and accessible name: "Go to", "Actions". */
  label: string;
  items: readonly CommandItem[];
}

export type CommandPalettePresentation =
  | {
      /** Whether it is shown. A closed palette renders nothing, so it opens empty each time. @default false */
      open: boolean;
      /** Called with `false` on a close request and after a choice. */
      onOpenChange: (open: boolean) => void;
      /** @default false */
      inline?: false;
      /** Draws the panel in Liquid Glass. @default false */
      glass?: boolean;
    }
  | {
      /** In the page instead of a dialog: a launcher or a search page. A choice runs and the palette stays. */
      inline: true;
      open?: never;
      onOpenChange?: never;
      glass?: never;
    };

export type CommandPaletteProps = CommandPalettePresentation & {
  /** The palette\'s accessible name, and the search line\'s: "Search commands". */
  label: string;
  placeholder?: string;
  /** Everything that can be chosen, in groups. Liuli filters them by what is typed, unless the app does. */
  groups: readonly CommandGroup[];
  /** Runs with the chosen item\'s id; the palette then closes. */
  onSelect: (id: string) => void;
  /** Hands filtering to the app: called with the text as it is typed, and `groups` is shown as given. For results fetched from Logic. */
  onQueryChange?: (query: string) => void;
  /** Shows a spinner in the search line while the app fetches. @default false */
  loading?: boolean;
  /** Shown when what is typed matches nothing: "No commands match". Defaults to "No matches" in the page's language. */
  noMatchesLabel?: string;
  /** Shown when nothing is typed and there is nothing to list yet: "Search people by name". Without it the space stays empty. */
  promptLabel?: string;
  /** Under the results, on a hairline: the keys that move, choose and close on a wide screen. `null` leaves it out; anything else replaces it. */
  footer?: Child | null;
  'data-testid'?: string;
};

const inWord = /[\p{L}\p{N}]/u;

/** How well a label matches: 0 from its start, 1 from the start of a later word, 2 inside a word, -1 not at all. */
function rank(label: string, typed: string): number {
  const text = label.toLowerCase();
  let at = text.indexOf(typed);
  if (at <= 0) return at;
  let best = 2;
  for (; at >= 0 && best === 2; at = text.indexOf(typed, at + 1)) if (!inWord.test(text[at - 1])) best = 1;
  return best;
}

/** The label's rank, else 3 when a keyword matches from the start of one of its words. */
function itemRank(item: CommandItem, typed: string): number {
  const own = rank(item.label, typed);
  if (own >= 0) return own;
  return item.keywords?.some(word => { const at = rank(word, typed); return at === 0 || at === 1; }) ? 3 : -1;
}

function filtered(groups: readonly CommandGroup[], typed: string): readonly CommandGroup[] {
  if (typed === '') return groups;
  return groups
    .map(group => {
      const tiers: CommandItem[][] = [[], [], [], []];
      for (const item of group.items) tiers[itemRank(item, typed)]?.push(item);
      return { label: group.label, items: tiers.flat() };
    })
    .filter(group => group.items.length > 0);
}

/** Type to find a command or a place, and run it from the keyboard. */
export function CommandPalette({
  open = false, onOpenChange, inline = false, label, placeholder, groups, onSelect, onQueryChange, loading = false,
  noMatchesLabel = liuliText('@liuli.noMatches'), promptLabel, footer, glass = false, 'data-testid': testId, ...attributes
}: CommandPaletteProps) {
  const listId = useId();
  // Open and closed are two sites, and a skipped site drops its state: a palette closed from
  // outside opens again empty, at the first row.
  const query = open ? useLocal('') : useLocal('');
  const active = open ? useLocal(-1) : useLocal(-1);
  const env = useEnv();
  const isCompact = env.sizeClass === 'compact';
  const shown = onQueryChange ? groups : filtered(groups, query.value.trim().toLowerCase());
  const flat = shown.flatMap(group => group.items);
  const rowId = (index: number) => `${listId}-${index}`;
  // The query last reported to an app that matches on its own: a cleared query is reported too,
  // or it would list the old matches on the next opening.
  const sent = useRef('');
  const report = (text: string) => { if (onQueryChange && sent.current !== text) { sent.current = text; onQueryChange(text); } };
  const close = () => { onOpenChange?.(false); query.set(''); active.set(-1); report(''); };
  const choose = (item: CommandItem | undefined) => { if (item && !item.disabled) { onSelect(item.id); if (!inline) close(); } };
  // The next row that can be chosen, from `from` in `direction`, stopping at the ends; -1 when none is.
  const step = (from: number, direction: 1 | -1) => {
    for (let index = from + direction; index >= 0 && index < flat.length; index += direction) if (!flat[index].disabled) return index;
    return from >= 0 && from < flat.length ? from : -1;
  };
  // The highlighted row is brought into view as it moves.
  const move = (index: number) => { if (index < 0) return; active.set(index); reveal(rowId(index)); };
  // The row moved to, while it can still be chosen; else the first that can be.
  const at = active.value >= 0 && active.value < flat.length && !flat[active.value].disabled ? active.value : step(-1, 1);
  const keys: EditorKeys = {
    ArrowDown: event => { event.preventDefault(); move(step(at, 1)); },
    ArrowUp: event => { event.preventDefault(); move(step(at, -1)); },
    Home: event => { event.preventDefault(); move(step(-1, 1)); },
    End: event => { event.preventDefault(); move(step(flat.length, -1)); },
    Enter: event => { event.preventDefault(); choose(flat[at]); },
  };
  let index = -1;
  const typed = query.value.trim() !== '';
  const note = flat.length > 0 ? undefined : typed || !onQueryChange && groups.length > 0 ? noMatchesLabel : promptLabel;
  const hints = footer === undefined ? (isCompact ? null : <KeyHints />) : footer;
  // Bound while closed too: that is what a shortcut is for.
  const shortcuts = groups.flatMap(group => group.items).filter(item => item.shortcut !== undefined).map(item => (
    <ItemShortcut key={item.id} keys={item.shortcut!} isEnabled={!item.disabled}
      run={() => { onSelect(item.id); if (open && !inline) close(); }} />
  ));
  const content = (
    <>
      <view className={r.search.base}>
        <Glyph name="search" side={20} className={r.searchIcon.base} />
        <input
          role="combobox"
          aria-label={label}
          aria-expanded
          aria-controls={listId}
          aria-activedescendant={at >= 0 ? rowId(at) : undefined}
          value={query.value}
          placeholder={placeholder}
          autoFocus={!inline}
          enterKeyHint="go"
          onChange={text => { if (text === query.value) return; query.set(text); active.set(-1); report(text); }}
          // Closed from outside, the query went with the closed site, unheard: focus on the next opening says so.
          onFocus={() => report(query.value)}
          keys={keys}
          data-testid={testId && `${testId}-search`}
          className={r.input.base}
        />
        {loading && <SpinnerMark className={r.spinner.base} />}
      </view>
      {flat.length === 0 ? (
        note !== undefined && <text role="status" className={r.note.base}>{note}</text>
      ) : (
        <scroll className={r.list.base}>
          <view id={listId} role="listbox" aria-label={label} className={r.group.base}>
            {shown.map(group => (
              <view key={group.label} role="group" aria-label={group.label} className={r.group.base}>
                <text aria-hidden className={r.groupLabel.base}>{group.label}</text>
                {group.items.map(item => {
                  index += 1;
                  const mine = index;
                  const shortcut = isCompact || item.shortcut === undefined ? undefined : keyCaps(item.shortcut);
                  const spoken = [typeof item.endContent === 'object' ? item.endContent.label : item.endContent, shortcut?.label].filter(part => part !== undefined);
                  return (
                    <button
                      key={item.id}
                      id={rowId(mine)}
                      role="option"
                      aria-selected={mine === at}
                      aria-label={spoken.length === 0 ? undefined : [item.label, ...spoken].join(', ')}
                      disabled={item.disabled}
                      onClick={() => choose(item)}
                      data-testid={testId && `${testId}-${item.id}`}
                      className={cx(r.option.base, mine === at && r.option.active)}
                    >
                      {item.icon !== undefined && (isIcon(item.icon)
                        ? <Glyph name={item.icon} className={r.optionIcon.base} />
                        : <view aria-hidden className={r.optionStart.base}>{item.icon}</view>)}
                      <view className={r.optionText.base}>
                        <text className={r.optionLabel.base}>{item.label}</text>
                        {item.description !== undefined && <text className={r.optionDescription.base}>{item.description}</text>}
                      </view>
                      {typeof item.endContent === 'string' && <text aria-hidden className={r.optionEnd.base}>{item.endContent}</text>}
                      {typeof item.endContent === 'object' && <view aria-hidden className={r.optionEndContent.base}>{item.endContent.content}</view>}
                      {shortcut !== undefined && <Kbd keys={shortcut.keys} className={r.optionShortcut.base} />}
                    </button>
                  );
                })}
              </view>
            ))}
          </view>
        </scroll>
      )}
      {hints !== null && <view className={r.footer.base}>{hints}</view>}
    </>
  );
  if (inline) {
    return <>{shortcuts}<view role="group" aria-label={label} data-testid={testId} {...dataOf(attributes)} className={cx(r.panel.base, r.panel.inline)}>{content}</view></>;
  }
  return (
    <>
    {shortcuts}
    <dialog
      open={open}
      onOpenChange={close}
      closedBy="any"
      aria-label={label}
      data-testid={testId} {...dataOf(attributes)}
      // On a wide screen it sits an eighth of the way down; on a phone it is docked to the top edge.
      style={isCompact ? undefined : { marginTop: Math.round(env.viewport.height * 0.12) }}
      className={cx(r.panel.base, r.panel.dialog, isCompact ? r.panel.compact : r.panel.regular, glass && r.panel.glass)}
    >
      {content}
    </dialog>
    </>
  );
}

/** Binds one row's shortcut; draws nothing. */
function ItemShortcut({ keys, run, isEnabled }: { keys: KeyCommandName; run: () => void; isEnabled: boolean }) {
  useKeyCommand(keys, run, { enabled: isEnabled });
  return null;
}

/** The keys a palette answers on a wide screen, as key caps with their words. */
function KeyHints() {
  const hint = (keys: readonly string[], spoken: string, words: string) => (
    <view className={r.footerHint.base}>
      <Kbd keys={keys} label={spoken} size="sm" />
      <text className={r.footerText.base}>{words}</text>
    </view>
  );
  return (
    <>
      {hint(['↑', '↓'], liuliText('@liuli.key.arrows'), liuliText('@liuli.command.move'))}
      {hint(['Enter'], liuliText('@liuli.key.enter'), liuliText('@liuli.command.choose'))}
      {hint(['Esc'], liuliText('@liuli.key.escape'), liuliText('@liuli.close'))}
    </>
  );
}
