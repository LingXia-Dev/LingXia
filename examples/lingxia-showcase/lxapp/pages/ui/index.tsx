import { cx, errorText, t, useAction, useLocal, type Child, type LinkTarget } from '@lingxia/view';
import '../../theme/index.css';
import { Banner } from '@liulidesign/core/Banner';
import { Button } from '@liulidesign/core/Button';
import { Card } from '@liulidesign/core/Card';
import { MetadataList } from '@liulidesign/core/MetadataList';
import { Section } from '@liulidesign/core/Section';
import { SegmentedControl } from '@liulidesign/core/SegmentedControl';
import { TextInput } from '@liulidesign/core/TextInput';
import type { View } from './$types';

type Pane = Pick<View, 'data' | 'actions'>;
type Failure = { readonly code: string } | null;
const shown = (value: unknown) => (value === undefined || value === null || value === '' ? '--' : String(value));

export function render({ data, actions }: View) {
  const type = data.currentType;
  if (type === 'toast' || type === 'actionsheet' || type === 'modal') return <Dialogs data={data} actions={actions} />;
  if (type === 'appearance') return <Appearance data={data} actions={actions} />;
  if (type === 'navbar') return <Navbar data={data} actions={actions} />;
  if (type === 'tabbar') return <Tabbar data={data} actions={actions} />;
  return <Navigation data={data} actions={actions} />;
}

/** The demo page frame, carrying the instance tag the lifecycle specs read. */
function UiPage({ data, error, children }: { data: View['data']; error?: Failure; children: Child }) {
  const failure = error && errorText(error);
  return (
    <page title={data.navTitle ?? t('title.ui')} data-testid="ui-page" data-instance-tag={String(data.instanceTag)} className="bg-canvas text-text">
      <scroll data-testid="page-scroll" className="grow basis-0">
        <view className="w-full max-w-3xl self-center px-4 pt-5 pb-10 gap-4">
          {failure ? <Banner tone="danger" data-testid="ui-chrome-error" title={failure} /> : null}
          {children}
        </view>
      </scroll>
    </page>
  );
}

/** A labeled value that opens a Logic picker. */
function Choice({ testId, label, value, onClick }: { testId: string; label: string; value: string; onClick: () => unknown }) {
  return (
    <view className="gap-1.5">
      <text className="text-sm font-medium">{label}</text>
      <button
        data-testid={testId}
        aria-label={`${label}: ${value}`}
        onClick={onClick}
        className="px-3 py-2 rounded-lg border border-line-strong bg-surface text-text active:bg-surface-sunken"
      >
        <view className="flex-row items-center justify-between gap-3">
          <text className="text-base">{value}</text>
          <text className="text-xs text-accent">{t('ui.change')}</text>
        </view>
      </button>
    </view>
  );
}

function Dialogs({ data, actions }: Pane) {
  const type = data.currentType;
  const toastTitle = useLocal(t('ui.helloToast'));
  const toastDuration = useLocal('2000');
  const toastModal = useLocal(false);
  const modalTitle = useLocal(t('ui.alert'));
  const modalContent = useLocal(t('ui.modalContent'));
  const modalCancel = useLocal(true);
  const cancelText = useLocal(t('common.cancel'));
  const confirmText = useLocal(t('common.ok'));
  const showToast = () =>
    actions.showToast({
      message: toastTitle.value,
      durationMs: parseInt(toastDuration.value, 10) || 2000,
      modal: toastModal.value,
    });
  const showModal = () =>
    actions.showModal({
      title: modalTitle.value,
      content: modalContent.value,
      showCancel: modalCancel.value,
      cancelText: cancelText.value,
      confirmText: confirmText.value,
    });
  return (
    <UiPage data={data}>
      {type === 'toast' && (
        <Section title={t('ui.toastParameters')}>
          <TextInput data-testid="toast-title" label={t('ui.message')} bind={toastTitle} placeholder={t('ui.enterToastMessage')} />
          <Choice testId="toast-style" label={t('ui.style')} value={t(TOAST_WORD[data.toastStyle])} onClick={actions.chooseToastStyle} />
          <TextInput data-testid="toast-duration" label={t('ui.durationMs')} bind={toastDuration} type="number" />
          <Choice
            testId="toast-position"
            label={t('ui.position')}
            value={t(TOAST_WORD[data.toastPosition])}
            onClick={actions.chooseToastPosition}
          />
          <checkbox data-testid="toast-modal" bind={toastModal} className="text-sm">
            {t('ui.toastModal')}
          </checkbox>
          <view className="grid gap-3 grid-cols-2">
            <Button variant="primary" data-testid="toast-show" onClick={showToast} label={t('ui.showToast')} />
            <Button data-testid="toast-hide" clickAction={actions.hideToast} label={t('ui.hideToast')} />
          </view>
        </Section>
      )}
      {type === 'actionsheet' && (
        <Section title={t('ui.actionSheet')}>
          <Button variant="primary" data-testid="actionsheet-show" clickAction={actions.showDemoActionSheet} label={t('ui.showActionSheet')} />
          {!!data.actionSheetResult && (
            <text data-testid="actionsheet-result" className="text-xs font-mono break-all whitespace-pre-wrap">
              {JSON.stringify(data.actionSheetResult, null, 2)}
            </text>
          )}
        </Section>
      )}
      {type === 'modal' && (
        <Section title={t('ui.modalParameters')}>
          <TextInput data-testid="modal-title" label={t('ui.titleOptional')} bind={modalTitle} placeholder={t('ui.leaveEmptyForNo')} />
          <view className="gap-1.5">
            <text className="text-sm font-medium">{t('ui.content')}</text>
            <textarea
              data-testid="modal-content"
              aria-label={t('ui.content')}
              bind={modalContent}
              placeholder={t('ui.enterModalContent')}
              className="h-24 px-3 py-2 rounded-lg border border-line-strong bg-surface text-base"
            />
          </view>
          <checkbox data-testid="modal-show-cancel" bind={modalCancel} className="text-sm">
            {t('ui.showCancelButton')}
          </checkbox>
          <TextInput data-testid="modal-cancel-text" label={t('ui.cancelButtonText')} bind={cancelText} placeholder={t('ui.cancelButtonText2')} />
          <TextInput data-testid="modal-confirm-text" label={t('ui.confirmButtonText')} bind={confirmText} placeholder={t('ui.confirmButtonText2')} />
          <Button variant="primary" data-testid="modal-show" onClick={showModal} label={t('ui.showModal')} />
        </Section>
      )}
      {type === 'modal' && !!data.modalResult && (
        <Section title={t('ui.modalResult')}>
          <text data-testid="modal-result" className="text-xs font-mono text-muted break-all whitespace-pre-wrap">
            {JSON.stringify(data.modalResult, null, 2)}
          </text>
          <Button variant="ghost" data-testid="modal-clear" clickAction={actions.clearModalResult} label={t('ui.clearResult')} />
        </Section>
      )}
    </UiPage>
  );
}

function Appearance({ data, actions }: Pane) {
  const { preference, resolved } = data.appearance;
  const set = useAction(actions.setAppearance);
  return (
    <UiPage data={data} error={set.error}>
      <Section
        title={t('ui.lightDark')}
        description={t('ui.autoFollowsTheHost')}
      >
        <SegmentedControl
          data-testid="ui-appearance"
          label={t('ui.lightDark')}
          value={preference}
          onChange={value => set.run(value as typeof preference)}
          items={[
            { value: 'auto', label: t('ui.theme.auto') },
            { value: 'light', label: t('ui.theme.light') },
            { value: 'dark', label: t('ui.theme.dark') },
          ]}
        />
        <MetadataList label={t('ui.lightDark')} items={[
          { key: 'preference', label: t('ui.preference'), value: shown(preference), content: <text data-testid="ui-appearance-preference" className="text-body text-text break-all">{shown(preference)}</text> },
          { key: 'resolved', label: t('ui.resolved'), value: shown(resolved), content: <text data-testid="ui-appearance-resolved" className="text-body text-text break-all">{shown(resolved)}</text> },
        ]} />
        <text className="text-xs text-muted">
          {t('ui.theResolvedThemeIs')}
        </text>
      </Section>
    </UiPage>
  );
}

function Navbar({ data, actions }: Pane) {
  const title = useLocal('');
  const home = useAction(actions.setHomeButton);
  const reset = useAction(actions.resetNavigationBar);
  return (
    <UiPage data={data} error={home.error ?? reset.error}>
      <Section title={t('ui.navigationbarApis')}>
        <TextInput data-testid="navbar-title-input" label={t('ui.title')} bind={title} placeholder={t('ui.enterTitle')} />
        <Button variant="primary" data-testid="navbar-set-title" onClick={() => title.value && actions.setNavigationBarTitle(title.value)} label={t('ui.setTitle')} />
        <view className="grid gap-2 grid-cols-3">
          <Button
            size="sm"
            data-testid="navbar-home-hide"
            onClick={() => home.run('hidden')}
            label={t('ui.hideHome')}
          />
          <Button
            size="sm"
            data-testid="navbar-home-auto"
            onClick={() => home.run('auto')}
            label={t('ui.autoHome')}
          />
          <Button variant="ghost" size="sm" data-testid="navbar-reset" onClick={reset.run} label={t('ui.reset')} />
        </view>
      </Section>
    </UiPage>
  );
}

function Tabbar({ data, actions }: Pane) {
  const itemText = useLocal(t('ui.newTab'));
  const badge = useLocal('99');
  const visible = useAction(actions.setTabBarVisible);
  const item = useAction(actions.updateTabBarItem);
  const patch = (patch: Parameters<typeof item.run>[0]['patch']) => item.run({ tab: 'api', patch });
  const pair = (left: Child, right: Child) => (
    <view className="grid gap-3 grid-cols-2">
      {left}
      {right}
    </view>
  );
  return (
    <UiPage data={data} error={visible.error ?? item.error}>
      <Section title={t('ui.visibilityControls')} description={t('ui.showOrHideThe')}>
        {pair(
          <Button variant="primary" data-testid="tabbar-show" onClick={() => visible.run(true)} label={t('ui.showTabbar')} />,
          <Button data-testid="tabbar-hide" onClick={() => visible.run(false)} label={t('ui.hideTabbar')} />,
        )}
        <TextInput data-testid="tabbar-item-text" label={t('ui.updateTab1Text')} bind={itemText} placeholder={t('ui.enterNewText')} />
        <Button variant="primary" data-testid="tabbar-item-update" onClick={() => patch({ label: itemText.value })} label={t('ui.update')} />
      </Section>
      <Section title={t('ui.redDotControls')} description={t('ui.showOrHideThe2')}>
        {pair(
          <Button variant="destructive" data-testid="tabbar-reddot-show" onClick={() => patch({ badge: true })} label={t('ui.showRedDot')} />,
          <Button data-testid="tabbar-reddot-hide" onClick={() => patch({ badge: null })} label={t('ui.hideRedDot')} />,
        )}
      </Section>
      <Section title={t('ui.badgeControls')} description={t('ui.setOrRemoveThe')}>
        <TextInput data-testid="tabbar-badge-input" label={t('ui.badgeText')} bind={badge} placeholder={t('ui.enterBadgeText')} />
        {pair(
          <Button variant="primary" data-testid="tabbar-badge-set" onClick={() => patch({ badge: badge.value })} label={t('ui.setBadge')} />,
          <Button data-testid="tabbar-badge-clear" onClick={() => patch({ badge: null })} label={t('ui.removeBadge')} />,
        )}
      </Section>
    </UiPage>
  );
}

// A row that navigates: `to` for a plain jump, `onClick` when Logic has to decide.
function NavLink({ testId, label, description, to, onClick }: { testId: string; label: string; description?: string; to?: LinkTarget; onClick?: () => unknown }) {
  return (
    <link
      data-testid={testId}
      to={to}
      onClick={onClick}
      className="px-4 py-3.5 rounded-none bg-transparent text-text text-left active:bg-surface-sunken"
    >
      <view className="flex-row items-center justify-between gap-3">
        <view className="grow basis-0 gap-1">
          <text className="text-sm font-medium">{label}</text>
          {!!description && <text className="text-xs text-muted">{description}</text>}
        </view>
        <text className="text-lg text-muted">›</text>
      </view>
    </link>
  );
}

function Counter({ id, label, value, hint, onClick }: { id: string; label: string; value: number; hint: string; onClick: () => unknown }) {
  return (
    <button
      data-testid={`lifecycle-bump-${id}`}
      aria-label={`${label}: ${value}`}
      onClick={onClick}
      className="px-2 py-4 rounded-xl bg-surface-sunken text-text active:bg-line"
    >
      <view className="items-center gap-1">
        <text data-testid={`lifecycle-${id}-counter`} className="text-2xl font-bold">
          {String(value)}
        </text>
        <text className="text-sm font-medium">{label}</text>
        <text className="text-[10px] text-muted">{hint}</text>
      </view>
    </button>
  );
}

function Navigation({ data, actions }: Pane) {
  const count = useLocal(0);
  const popup = useLocal(false);
  const push = useAction(actions.demoNavigateTo);
  const events = data.events;
  const pushFailure = push.error && errorText(push.error, t('ui.stackFull'));
  return (
    <page data-testid="ui-page" title={data.navTitle ?? t('title.ui')} data-instance-tag={String(data.instanceTag)} className="bg-canvas text-text">
      <scroll data-testid="page-scroll" className="grow basis-0">
        <view className="w-full max-w-3xl self-center px-4 pt-5 pb-10 gap-4">
          {pushFailure ? <Banner tone="danger" data-testid="ui-chrome-error" title={pushFailure} /> : null}
          <Card padding="none" className="divide-y divide-line">
            <NavLink
              testId="ui-navigate-to"
              label={t('ui.pushThisPageAgain')}
              description={t('ui.eachEntryCreatesA')}
              onClick={push.run}
            />
            <NavLink testId="ui-navigate-back" label={t('ui.backToPreviousPage')} to={{ back: 1 }} />
            <NavLink testId="ui-redirect-to" label={t('ui.replaceThisPageRedirectto')} to={{ page: 'ui', params: { type: 'navigation' }, replace: true }} />
            <NavLink testId="ui-switch-tab" label={t('ui.jumpToTabPage')} to={{ tab: 'home' }} />
          </Card>
          <Section title={t('ui.logicInstance')} description={t('ui.pushThisPageAgain2')}>
            <MetadataList label={t('ui.logicInstance')} items={[
              { key: 'instance', label: t('ui.thisInstance'), value: shown(`#${data.instanceTag || '-'}`), content: <text data-testid="lifecycle-instance-tag" className="text-body text-text break-all">{shown(`#${data.instanceTag || '-'}`)}</text> },
              { key: 'previous', label: t('ui.previousInstance'), value: shown(`#${data.previousInstanceTag || '-'}`), content: <text data-testid="lifecycle-previous-tag" className="text-body text-text break-all">{shown(`#${data.previousInstanceTag || '-'}`)}</text> },
            ]} />
            <text className="text-[11px] text-muted">{t('ui.thePreviousTagIs')}</text>
          </Section>
          <Section
            title={t('ui.stateThatResetsAnd')}
            description={t('ui.logicAndViewReset')}
          >
            <view className="grid gap-3 grid-cols-3">
              <Counter
                id="logic"
                label={t('ui.logic1')}
                value={data.logicCounter}
                hint={t('ui.thisSetdata')}
                onClick={actions.bumpLogicCounter}
              />
              <Counter id="view" label={t('ui.view1')} value={count.value} hint={t('ui.uselocal')} onClick={() => count.set(count.value + 1)} />
              <Counter
                id="module"
                label={t('ui.module1')}
                value={data.moduleCounter}
                hint={t('ui.moduleScope')}
                onClick={actions.bumpModuleCounter}
              />
            </view>
            <Button variant="primary" data-testid="lifecycle-open-popup" onClick={() => popup.set(true)} label={t('ui.openViewPopup')} />
          </Section>
          <Section title={t('ui.lifecycleOfThisInstance')} description={t('ui.storedInPageData')}>
            <view data-testid="lifecycle-events" className="gap-2">
              {events.map((event, index) => (
                <text key={String(index)} className="px-3 py-2 rounded-lg border border-line bg-surface-sunken text-xs font-mono break-all">
                  {event}
                </text>
              ))}
              {!events.length && <text className="text-xs text-muted">{t('ui.noEventsYet')}</text>}
            </view>
            <text className="text-[11px] text-muted">
              {t('ui.backgroundingFiresOnhideOnshow')}
            </text>
          </Section>
          <Placement data={data} actions={actions} />
        </view>
      </scroll>
      {popup.value && (
        <view data-testid="lifecycle-popup" className="absolute inset-0 z-10 items-center-safe justify-center-safe px-8">
          <button
            data-testid="lifecycle-popup-backdrop"
            aria-label={t('ui.closePopup')}
            onClick={() => popup.set(false)}
            className="absolute inset-0 rounded-none bg-scrim"
          />
          <Card variant="floating" padding="lg" className="w-full max-w-xs">
            <text className="text-base font-semibold text-center">{t('ui.viewPopup')}</text>
            <text className="text-xs text-muted text-center">
              {t('ui.leaveThisPageWith')}
            </text>
            <Button data-testid="lifecycle-popup-close" onClick={() => popup.set(false)} label={t('ui.close')} />
          </Card>
        </view>
      )}
    </page>
  );
}

// What opens decides where it can go: a page floats or gets a window, a web page or another
// lxapp docks beside the main page.
const contents = { page: ['float', 'window'], web: ['aside'], app: ['aside'] } as const;
type Content = keyof typeof contents;
const contentOptions = () =>
  (Object.keys(contents) as Content[]).map(value => ({ value, label: t(`ui.content.${value}`), hint: t(`ui.contentHint.${value}`) }));
const placementOptions = (content: Content) =>
  contents[content].map(value => ({ value, label: t(`ui.kind.${value}`), hint: t(`ui.kindHint.${value}`) }));
/** The Logic action's verb for a content and placement. */
const verbOf = (content: Content, placement: Placement) => (content === 'app' ? 'lxapp' : placement);
type Placement = (typeof contents)[Content][number];
/** The toast style or position the Logic holds, by its word. */
const TOAST_WORD = {
  default: 'ui.toast.default', success: 'ui.toast.success', danger: 'ui.toast.danger', loading: 'ui.toast.loading',
  top: 'ui.toast.top', center: 'ui.toast.center', bottom: 'ui.toast.bottom',
} as const;
const OPTION_WORD = {
  left: 'ui.option.left', right: 'ui.option.right', top: 'ui.option.top', bottom: 'ui.option.bottom',
  center: 'ui.option.center', system: 'ui.option.system', full: 'ui.option.full',
} as const;
const optionWord = (value: keyof typeof OPTION_WORD) => t(OPTION_WORD[value]);
const titled = <T extends keyof typeof OPTION_WORD>(values: readonly T[]) => values.map(value => ({ value, label: optionWord(value) }));

function parseSize(raw: string, label: string): number | `${number}%` | undefined {
  const value = raw.trim();
  if (!value) return undefined;
  const percent = value.endsWith('%');
  const amount = Number(percent ? value.slice(0, -1).trim() : value);
  if (!Number.isFinite(amount) || amount <= 0 || (percent && amount > 100))
    throw new Error(
      percent ? t('ui.sizePercent', { label }) : t('ui.sizePx', { label }),
    );
  return percent ? `${amount}%` : amount;
}

function Options<T extends string>({
  label,
  testId,
  value,
  onSelect,
  options,
  disabled,
}: {
  label: string;
  testId: string;
  value: T;
  onSelect: (value: T) => void;
  options: readonly { value: T; label: string }[];
  disabled?: boolean;
}) {
  return (
    <view className="gap-2">
      <text className="text-xs text-muted uppercase">{label}</text>
      <view className={cx('grid gap-2', options.length > 3 ? 'grid-cols-2' : 'grid-cols-3')}>
        {options.map(option => (
          <Button
            key={option.value}
            size="sm"
            variant={value === option.value ? 'primary' : 'secondary'}
            data-testid={`${testId}-${option.value}`}
            isDisabled={disabled}
            onClick={() => onSelect(option.value)}
            label={option.label}
          />
        ))}
      </view>
    </view>
  );
}

/** Opens a page, a web page or another lxapp outside the main stack with `lx.nav.go`'s `placement`. */
function Placement({ data, actions }: Pane) {
  const content = useLocal<Content>('web');
  const chosen = useLocal<Placement>('aside');
  const places = placementOptions(content.value);
  // A content that cannot go where the last one went takes its first placement.
  const kind = places.find(place => place.value === chosen.value)?.value ?? places[0].value;
  const edge = useLocal<'left' | 'right' | 'top' | 'bottom'>('right');
  const position = useLocal<'center' | 'top' | 'bottom' | 'left' | 'right'>('center');
  const chrome = useLocal<'system' | 'full'>('full');
  const width = useLocal('');
  const height = useLocal('');
  const attempted = useLocal(false);
  const opening = useAction(actions.openSurfaceDemo);
  const show = useAction(actions.showActiveSurface);
  const hide = useAction(actions.hideActiveSurface);
  const close = useAction(actions.closeActiveSurface);
  const { active, visible, status } = data.surfaceDemo;
  let sizeError = '';
  let size: { width?: ReturnType<typeof parseSize>; height?: ReturnType<typeof parseSize> } = {};
  try {
    size = { width: parseSize(width.value, t('ui.width')), height: parseSize(height.value, t('ui.height')) };
  } catch (error) {
    sizeError = error instanceof Error ? error.message : String(error);
  }
  const open = () => {
    attempted.set(true);
    if (!sizeError)
      opening.run({ verb: verbOf(content.value, kind), edge: edge.value, position: position.value, chrome: chrome.value, ...size });
  };
  const failure = show.error
    ? t('ui.showFailed', { reason: show.error.code })
    : hide.error
      ? t('ui.hideFailed', { reason: hide.error.code })
      : (opening.error ?? close.error) && errorText((opening.error ?? close.error)!);
  return (
      <Section title={t('ui.openOutsideTheStack')}
        description={`${contentOptions().find(item => item.value === content.value)?.hint} ${places.find(item => item.value === kind)?.hint}`}>
        <Options label={t('ui.content')} testId="surface-content" value={content.value} onSelect={content.set} options={contentOptions()} disabled={active} />
        <Options label={t('ui.placement')} testId="surface-placement" value={kind} onSelect={chosen.set} options={places} disabled={active} />
        {kind === 'aside' && <Options label={t('ui.edge')} testId="surface-edge" value={edge.value} onSelect={edge.set} options={titled(['left', 'right', 'top', 'bottom'])} />}
        {kind === 'float' && (
          <Options label={t('ui.position')} testId="surface-position" value={position.value} onSelect={position.set} options={titled(['center', 'top', 'bottom', 'left', 'right'])} />
        )}
        {kind === 'window' && <Options label={t('ui.chrome')} testId="surface-chrome" value={chrome.value} onSelect={chrome.set} options={titled(['system', 'full'])} />}
        <view className="grid gap-2 grid-cols-2">
          <TextInput data-testid="surface-width" label={t('ui.widthPxOr')} bind={width} placeholder={t('ui.widthPxOr2')} />
          <TextInput data-testid="surface-height" label={t('ui.heightPxOr')} bind={height} placeholder={t('ui.heightPxOr2')} />
        </view>
        {attempted.value && !!sizeError && (
          <text data-testid="size-error" className="text-xs text-danger">
            {sizeError}
          </text>
        )}
        <Button variant="primary" data-testid="open-surface" data-surface-width={width.value} data-surface-height={height.value} isDisabled={active} onClick={open} label={active ? t('ui.surfaceOpen') : t('ui.openSurface')} />
        <text className="text-xs text-muted">{t('ui.placementAppliesOnOpen')}</text>
        {active && (
          <view className="grid gap-2 grid-cols-3">
            <Button variant="primary" size="sm" data-testid="surface-parent-show" isDisabled={visible} onClick={show.run} label={t('ui.show')} />
            <Button size="sm" data-testid="surface-parent-hide" isDisabled={!visible} onClick={hide.run} label={t('ui.hide')} />
            <Button size="sm" variant="destructive" data-testid="surface-parent-close" onClick={close.run} label={t('ui.close')} />
          </view>
        )}
        {failure ? <Banner tone="danger" data-testid="surface-error" title={failure} /> : null}
        <text data-testid="surface-status" className="px-3 py-2 rounded-lg bg-surface-sunken text-sm font-mono break-all">
          {statusText(status)}
        </text>
      </Section>
  );
}

function statusText(status: View['data']['surfaceDemo']['status']) {
  switch (status.kind) {
    case 'notSupported': return t('ui.notSupported');
    case 'opened': return t('ui.surface.opened', { surface: status.surface, placement: status.placement });
    case 'shown': return t('ui.surface.shown', { source: status.source });
    case 'hidden': return t('ui.surface.hidden', { source: status.source });
    case 'closed': return t('ui.surface.closed', { reason: status.reason });
    case 'message': return status.closed
      ? t('ui.surface.messageClosed', { text: status.text, reason: status.closed })
      : t('ui.surface.message', { text: status.text });
    default: return t('ui.noMessage');
  }
}
