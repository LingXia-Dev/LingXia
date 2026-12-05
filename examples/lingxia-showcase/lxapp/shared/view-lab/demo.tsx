// The View catalogue's one demo shape, the group page built from it and the index of groups.
import { t, useView, type Child, type Component, type PageView } from '@lingxia/view';
import { chrome, count, demos, groups, missing, type GroupId, type Words } from './text';

const anyKey = t as (key: string, args?: Readonly<Record<string, unknown>>) => string;
const speak = (words: Words): string => (typeof words === 'string' ? anyKey(words) : anyKey(words.key, words.args));

/** Speaks lab words in the page's language. */
export function useSay() {
  return speak;
}

/** What the page is given for bars and keyboard, as attributes specs measure against. */
function useInsets() {
  const { insets, safeArea, keyboard } = useView().env;
  return {
    'data-inset-top': String(insets.top), 'data-inset-right': String(insets.right),
    'data-inset-bottom': String(insets.bottom), 'data-inset-left': String(insets.left),
    'data-safe-top': String(safeArea.top), 'data-safe-right': String(safeArea.right),
    'data-safe-bottom': String(safeArea.bottom), 'data-safe-left': String(safeArea.left),
    'data-keyboard': String(keyboard.height),
  } as const;
}

/**
 * The lab's scrolling page. `view` is a tab: under its see-through bar the page ends on a plate,
 * so the tab labels have something to read on while rows pass under them.
 */
export function LabPage({ title, testId, children }: { title: string; testId: string; children?: Child }) {
  const { insets, safeArea, keyboard } = useView().env;
  const bar = keyboard.height > 0 ? 0 : insets.bottom - safeArea.bottom;
  return (
    <page title={title} data-testid={testId} {...useInsets()} className="bg-canvas text-text">
      <scroll data-testid="page-scroll" className="grow basis-0">
        <view className="w-full max-w-3xl self-center px-4 pt-5 pb-10 gap-4">{children}</view>
      </scroll>
      {bar > 0 ? (
        <view aria-hidden data-testid="page-bar-plate" style={{ height: insets.bottom }}
          className="absolute left-0 right-0 bottom-0 bg-surface/95 border-t border-line" />
      ) : null}
    </page>
  );
}

/** A demo's state in words; `state` is the same state as stable text for specs. */
export function Readout({ testId, state, children }: { testId: string; state: string; children?: Child }) {
  return <text data-testid={testId} data-state={state} className="text-xs text-muted tabular-nums">{children}</text>;
}


/** A plain title, one sentence on what to try, then the live demo on a card. */
export function Demo({ title, sentence, testId, children }: { title: string; sentence: string; testId: string; children?: Child }) {
  return (
    <view className="gap-2">
      <view className="gap-1 px-1">
        <text role="heading" headingLevel={2} className="text-base font-semibold">{title}</text>
        <text className="text-sm text-muted">{sentence}</text>
      </view>
      <view data-testid={testId} className="p-4 gap-3 rounded-2xl border border-line bg-surface">{children}</view>
    </view>
  );
}

/**
 * What a demo needs from its page's Logic. A group page's View must provide it, so a demo moved to
 * a page whose Logic lacks its data or actions fails the type check.
 */
export type Needs<D, A = {}> = { view: PageView<A, D> };

/** One group of the catalogue: its demos in order, then what the group does not show yet. */
export function GroupPage<G extends GroupId, V extends PageView<any, any>>({ id, view, bodies, endRoom = 0, only }: {
  id: G; view: V; bodies: Record<keyof (typeof demos)[G], Component<{ view: V }>>; endRoom?: number; only?: string;
}) {
  const t = useSay();
  const { safeArea } = useView().env;
  const words = demos[id] as Record<string, { testId: string; title: Words; try: Words }>;
  const drawn = bodies as Record<string, Component<{ view: V }>>;
  const keys = only && only in words ? [only] : Object.keys(words);
  return (
    <LabPage title={t(groups.find(group => group.id === id)!.title)} testId={`view-group-${id}`}>
      {keys.map(key => {
        const Body = drawn[key];
        return <Demo key={key} title={t(words[key].title)} sentence={t(words[key].try)} testId={words[key].testId}><Body view={view} /></Demo>;
      })}
      {missing[id].length > 0 ? (
        <view data-testid="view-group-missing" className="gap-1 px-1 pt-2">
          <text className="text-xs font-semibold text-muted">{t(chrome.missing)}</text>
          {missing[id].map(item => <text key={item as string} className="text-xs text-faint">{t(item)}</text>)}
        </view>
      ) : null}
      {/* A demo's fixed element sits over the screen's bottom edge; the page ends with room for it, past the safe area. */}
      {endRoom > 0 ? <view data-testid="view-group-end-room" style={{ height: endRoom + safeArea.bottom }} /> : null}
    </LabPage>
  );
}

/** The catalogue's first screen: one row per group, with what it holds and how many demos. */
export function Index() {
  const t = useSay();
  return (
    <LabPage title={t('title.view')} testId="view-index">
      <text className="px-4 text-sm text-muted">{t(chrome.index)}</text>
      <view role="list" className="rounded-2xl border border-line bg-surface divide-y divide-line">
        {groups.map(group => (
          <view key={group.id} role="listitem">
            <link data-testid={`view-index-${group.id}`} to={{ page: group.page }}
              className="flex-row items-center gap-3 px-4 py-3 active:bg-surface-sunken">
              <view className="grow basis-0 min-w-0 gap-0.5 items-start">
                <text className="text-base font-medium text-start">{t(group.title)}</text>
                <text className="text-sm text-muted text-start">{t(group.line)}</text>
              </view>
              <text data-testid={`view-index-${group.id}-count`} data-count={String(Object.keys(demos[group.id]).length)} className="text-sm text-muted tabular-nums">{t(count(Object.keys(demos[group.id]).length))}</text>
              <vector paths={[{ d: 'M9 18l6-6-6-6', fill: 'none', stroke: 'currentColor', strokeWidth: 1.5 }]} className="shrink-0 w-4 h-4 text-faint rtl:-scale-x-100" />
            </link>
          </view>
        ))}
      </view>
    </LabPage>
  );
}
