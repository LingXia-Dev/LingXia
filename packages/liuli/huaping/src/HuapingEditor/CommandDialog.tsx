import { useRef } from '@lingxia/view';
import { CommandPalette, type CommandGroup, type CommandItem } from '@liulidesign/core/CommandPalette';
import type { MenuEntry } from '@liulidesign/core/Menu';
import type { Tool } from '../edit/act';
import { huapingText } from '../i18n/text';
import { toolIcons } from './icons';
import { caps, letterOf } from './keys';
import { nameOf } from './ToolBar';

/** Something to do that no menu has. */
export interface Command {
  readonly id: string;
  readonly label: string;
  readonly keys?: string;
  readonly run: () => void;
}

type Found = CommandItem & { readonly run: () => void };

/** The rows of a menu and of the menus in it, one after another; a row that leads to another page is not among them. */
function flat(entries: readonly MenuEntry[], within?: string): Found[] {
  return entries.flatMap((entry): Found[] => {
    if ('options' in entry) {
      return entry.options.map(({ value, label, disabled }) => ({ id: `${within}-${value}`, label: within ? `${within}: ${label}` : label, disabled, run: () => entry.onChange(value) }));
    }
    if ('value' in entry) return [{ id: entry.id ?? entry.label, label: entry.label, icon: entry.icon, disabled: entry.disabled, run: () => entry.onChange(!entry.value) }];
    if ('items' in entry && entry.items) return flat(entry.items, entry.label);
    if (!('onClick' in entry) || !entry.onClick) return [];
    const { id = entry.label, label, icon, disabled, onClick, endContent } = entry;
    return [{ id, label, icon, disabled, run: onClick, endContent: typeof endContent === 'string' ? endContent : undefined, keywords: within ? [id, within] : [id] }];
  });
}

/** Finds anything the board can do by its name, and does it. */
export function CommandDialog({ menu, tools, others, isKeyed, onTool, onDone, testId }: {
  /** What can be done with what is picked and with the board, its keys as text. */
  readonly menu: readonly MenuEntry[];
  readonly tools: readonly Tool[];
  readonly others: readonly Command[];
  /** Whether there are keys to learn. */
  readonly isKeyed: boolean;
  readonly onTool: (tool: Tool) => void;
  /** Runs once the window is gone, with what was chosen. */
  readonly onDone: (run?: () => void) => void;
  readonly testId?: string;
}) {
  const chosen = useRef<(() => void) | undefined>(undefined);
  const groups: (CommandGroup & { items: Found[] })[] = [
    { label: huapingText('@huaping.editing'), items: flat(menu).filter(({ id }) => id !== 'commands') },
    { label: huapingText('@huaping.tools'), items: tools.map(tool => ({ id: `tool-${tool}`, label: nameOf(tool), icon: toolIcons[tool], keywords: [tool], endContent: isKeyed ? letterOf(tool) : undefined, run: () => onTool(tool) })) },
    { label: huapingText('@huaping.board'), items: others.map(({ id, label, keys, run }) => ({ id, label, keywords: [id], endContent: isKeyed && keys ? chordText(keys) : undefined, run })) },
  ].filter(({ items }) => items.length);
  return (
    <CommandPalette
      open
      label={huapingText('@huaping.commands')}
      placeholder={huapingText('@huaping.commandsHint')}
      groups={groups}
      onSelect={id => { chosen.current = groups.flatMap(({ items }) => items).find(item => item.id === id)?.run; }}
      onOpenChange={() => onDone(chosen.current)}
      data-testid={testId}
    />
  );
}

/** A shortcut in one piece, to stand at the end of a row. */
export const chordText = (chord: string) => caps(chord).join(' ');
