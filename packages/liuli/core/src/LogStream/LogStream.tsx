import { cx, List, useEnv, useLocal } from '@lingxia/view';
import { liuliText } from '../i18n/text';
import { JumpToLatest, useFollowLatest } from '../JumpToLatest/JumpToLatest';
import { SearchField } from '../SearchField/SearchField';
import { ToggleButton } from '../ToggleButton/ToggleButton';
import { ButtonGroup } from '../ButtonGroup/ButtonGroup';
import { dataOf } from '../internal/data';
import { ansiRuns, ansiText, type AnsiRun } from './ansi';
import { logStreamRecipe as r } from './LogStream.recipe';

export type LogLevel = 'debug' | 'info' | 'warn' | 'error';

export interface LogEntry {
  /** Stable across appends; keys the row. */
  id: string;
  /** When it was logged, in epoch ms. */
  time: number;
  level: LogLevel;
  /** One line; ANSI color codes in it are drawn in the theme's colors. */
  text: string;
  /** What wrote it: a service, a step, a file. */
  source?: string;
}

export interface LogStreamProps {
  /** The lines, oldest first; append to grow the log. */
  items: readonly LogEntry[];
  /** Names the log for assistive tech: "Build output". */
  label: string;
  /** Each line starts with its time of day, to the millisecond. @default true */
  hasTimestamps?: boolean;
  /** The level toggles, search and pause above the log. @default true */
  hasToolbar?: boolean;
  className?: string;
  /** On the root; the list gets `<testid>-list`, each line `<testid>-<id>`, the controls `<testid>-levels`, `-search` and `-pause`. */
  'data-testid'?: string;
}

const allLevels: readonly LogLevel[] = ['debug', 'info', 'warn', 'error'];
// Fixed-width tokens, as logs print them; the row's name says the level in the page's language.
const tokens: Record<LogLevel, string> = { debug: 'DEBUG', info: 'INFO ', warn: 'WARN ', error: 'ERROR' };

const clocks = new Map<string, Intl.DateTimeFormat>();
function clockOf(language: string, timeZone: string | undefined): Intl.DateTimeFormat {
  const key = `${language}|${timeZone ?? ''}`;
  let clock = clocks.get(key);
  if (!clock) {
    clock = new Intl.DateTimeFormat(language, { hour: '2-digit', minute: '2-digit', second: '2-digit', hourCycle: 'h23', timeZone });
    clocks.set(key, clock);
  }
  return clock;
}

/** Splits runs further where `query` matches the line's text, case ignored; the matches carry `isMatch`. */
function marked(runs: readonly AnsiRun[], query: string): (AnsiRun & { isMatch?: boolean })[] {
  if (query === '') return [...runs];
  const plain = runs.map(run => run.text).join('');
  const lower = plain.toLowerCase();
  const needle = query.toLowerCase();
  const hits: [number, number][] = [];
  for (let at = lower.indexOf(needle); at >= 0; at = lower.indexOf(needle, at + needle.length)) hits.push([at, at + needle.length]);
  if (hits.length === 0) return [...runs];
  const out: (AnsiRun & { isMatch?: boolean })[] = [];
  let start = 0;
  for (const run of runs) {
    const end = start + run.text.length;
    let cut = start;
    for (const [from, to] of hits) {
      if (to <= cut || from >= end) continue;
      if (from > cut) out.push({ ...run, text: plain.slice(cut, from) });
      const stop = Math.min(to, end);
      out.push({ ...run, text: plain.slice(Math.max(from, cut), stop), isMatch: true });
      cut = stop;
    }
    if (cut < end) out.push({ ...run, text: plain.slice(cut, end) });
    start = end;
  }
  return out;
}

/**
 * A live log: one fixed-width line per entry, each with its time and level, in a List that follows new
 * lines while the reader is at the end and holds still while they read further up. Above it, toggles
 * filter by level, a search keeps the lines that match and marks the match, and pause stops new lines
 * from showing until it is released.
 */
export function LogStream({ items, label, hasTimestamps = true, hasToolbar = true, className, 'data-testid': testId, ...attributes }: LogStreamProps) {
  const env = useEnv();
  const levels = useLocal<readonly string[]>(allLevels);
  const query = useLocal('');
  // Paused, the log holds through the last line shown, by id, so lines dropped from the start do not shift it;
  // '' is a pause of an empty log. Once that line itself is dropped, there is nothing left to hold.
  const pausedAt = useLocal<string | null>(null);
  const pausedIndex = pausedAt.value === null ? -1 : items.findIndex(entry => entry.id === pausedAt.value);
  const held = pausedAt.value === '' ? [] : pausedIndex < 0 ? items : items.slice(0, pausedIndex + 1);
  const needle = query.value.trim();
  const lower = needle.toLowerCase();
  const shown = held.filter(entry => levels.value.includes(entry.level) && (lower === '' || ansiText(entry.text).toLowerCase().includes(lower)));
  const scroll = useFollowLatest(shown, entry => entry.id);
  const atTop = useLocal(true);
  const waiting = items.length - held.length;
  const clock = hasTimestamps ? clockOf(env.language, env.timeZone) : null;
  const timeOf = (time: number) => `${clock!.format(time)}.${String(((time % 1000) + 1000) % 1000).padStart(3, '0')}`;
  const sub = (part: string) => (testId ? `${testId}-${part}` : undefined);

  const row = (entry: LogEntry) => {
    const runs = marked(ansiRuns(entry.text), needle);
    const plain = ansiText(entry.text);
    const time = clock ? timeOf(entry.time) : null;
    const name = [liuliText(`@liuli.log.${entry.level}`), time, entry.source, plain].filter(Boolean).join(', ');
    return (
      <text aria-label={name} className={cx(r.row.base, r.row.level[entry.level])} data-testid={sub(entry.id)}>
        {time !== null && <span className={r.time.base}>{`${time} `}</span>}
        <span className={cx(r.level.base, r.level.level[entry.level])}>{`${tokens[entry.level]} `}</span>
        {entry.source !== undefined && <span className={r.source.base}>{`[${entry.source}] `}</span>}
        {runs.map((run, index) => (
          <span
            key={`r${index}`}
            className={cx(run.color && r.text.color[run.color], run.isBold && r.text.bold, run.isDim && r.text.dim, run.isMatch && r.match.base)}
          >
            {run.text}
          </span>
        ))}
      </text>
    );
  };

  const empty = items.length === 0 ? liuliText('@liuli.log.empty') : shown.length === 0 ? liuliText('@liuli.log.noMatch') : null;
  return (
    <view className={cx(r.root.base, className)} data-testid={testId} {...dataOf(attributes)}>
      {hasToolbar && (
        <view className={r.toolbar.base}>
          <ButtonGroup label={liuliText('@liuli.log.levels')} size="sm" data-testid={sub('levels')}>
            {allLevels.map(level => (
              <ToggleButton
                key={level}
                label={liuliText(`@liuli.log.${level}`)}
                value={levels.value.includes(level)}
                onChange={isOn => levels.set(allLevels.filter(each => each === level ? isOn : levels.value.includes(each)))}
                data-testid={sub(`levels-${level}`)}
              />
            ))}
          </ButtonGroup>
          <SearchField label={liuliText('@liuli.log.search')} labelHidden bind={query} size="sm" className={r.search.base} data-testid={sub('search')} />
          <ToggleButton
            label={pausedAt.value === null ? liuliText('@liuli.log.pause') : liuliText('@liuli.log.resume', { count: waiting })}
            labelHidden
            icon="pause"
            pressedIcon="play"
            size="sm"
            value={pausedAt.value !== null}
            onChange={isPaused => pausedAt.set(isPaused ? items[items.length - 1]?.id ?? '' : null)}
            data-testid={sub('pause')}
          />
        </view>
      )}
      <view className={r.frame.base}>
        {empty !== null ? (
          <text className={r.empty.base} data-testid={sub('empty')}>{empty}</text>
        ) : (
          <List
            aria-label={label}
            items={shown}
            getKey={entry => entry.id}
            ref={scroll.ref}
            anchor={scroll.anchor}
            scrollEdgeAction={event => {
              if (event.edge === 'start') atTop.set(event.at);
              return scroll.scrollEdgeAction(event);
            }}
            renderItem={row}
            className={cx(r.list.base, !atTop.value && r.list.more)}
            data-testid={sub('list')}
          />
        )}
        {empty === null && <JumpToLatest scroll={scroll} label={liuliText('@liuli.log.latest', { count: scroll.unseen })} data-testid={sub('latest')} />}
      </view>
    </view>
  );
}
