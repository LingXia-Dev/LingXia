import { cx, errorText, t, useAction, useLocal, type Child, type LinkTarget } from '@lingxia/view';
import '../../theme/index.css';
import { Button, Card, ErrorState, Field, InfoList, InfoRow, Page, Section, Segmented } from '../../shared/ui';
import type { View } from './$types';

type Pane = Pick<View, 'data' | 'actions'>;
type Failure = { readonly code: string } | null;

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
  return (
    <Page testId="ui-page" title={data.navTitle ?? t('title.ui')} data={{ 'data-instance-tag': String(data.instanceTag) }}>
      <ErrorState testId="ui-chrome-error" error={error ?? null} />
      {children}
    </Page>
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
          <Field testId="toast-title" label={t('ui.message')} bind={toastTitle} placeholder={t('ui.enterToastMessage')} />
          <Choice testId="toast-style" label={t('ui.style')} value={t(TOAST_WORD[data.toastStyle])} onClick={actions.chooseToastStyle} />
          <Field testId="toast-duration" label={t('ui.durationMs')} bind={toastDuration} type="number" />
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
            <Button testId="toast-show" onClick={showToast}>
              {t('ui.showToast')}
            </Button>
            <Button variant="secondary" testId="toast-hide" onClick={actions.hideToast}>
              {t('ui.hideToast')}
            </Button>
          </view>
        </Section>
      )}
      {type === 'actionsheet' && (
        <Section title={t('ui.actionSheet')}>
          <Button testId="actionsheet-show" onClick={actions.showDemoActionSheet}>
            {t('ui.showActionSheet')}
          </Button>
          {!!data.actionSheetResult && (
            <text data-testid="actionsheet-result" className="text-xs font-mono break-all whitespace-pre-wrap">
              {JSON.stringify(data.actionSheetResult, null, 2)}
            </text>
          )}
        </Section>
      )}
      {type === 'modal' && (
        <Section title={t('ui.modalParameters')}>
          <Field testId="modal-title" label={t('ui.titleOptional')} bind={modalTitle} placeholder={t('ui.leaveEmptyForNo')} />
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
          <Field testId="modal-cancel-text" label={t('ui.cancelButtonText')} bind={cancelText} placeholder={t('ui.cancelButtonText2')} />
          <Field testId="modal-confirm-text" label={t('ui.confirmButtonText')} bind={confirmText} placeholder={t('ui.confirmButtonText2')} />
          <Button testId="modal-show" onClick={showModal}>
            {t('ui.showModal')}
          </Button>
        </Section>
      )}
      {type === 'modal' && !!data.modalResult && (
        <Section title={t('ui.modalResult')}>
          <text data-testid="modal-result" className="text-xs font-mono text-muted break-all whitespace-pre-wrap">
            {JSON.stringify(data.modalResult, null, 2)}
          </text>
          <Button variant="ghost" testId="modal-clear" onClick={actions.clearModalResult}>
            {t('ui.clearResult')}
          </Button>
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
        <Segmented
          testId="ui-appearance"
          value={preference}
          onChange={set.run}
          options={[
            { value: 'auto', label: t('ui.theme.auto') },
            { value: 'light', label: t('ui.theme.light') },
            { value: 'dark', label: t('ui.theme.dark') },
          ]}
        />
        <InfoList>
          <InfoRow label={t('ui.preference')} value={preference} testId="ui-appearance-preference" />
          <InfoRow label={t('ui.resolved')} value={resolved} testId="ui-appearance-resolved" />
        </InfoList>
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
        <Field testId="navbar-title-input" label={t('ui.title')} bind={title} placeholder={t('ui.enterTitle')} />
        <Button testId="navbar-set-title" onClick={() => title.value && actions.setNavigationBarTitle(title.value)}>
          {t('ui.setTitle')}
        </Button>
        <view className="grid gap-2 grid-cols-3">
          <Button
            variant="secondary"
            size="sm"
            testId="navbar-home-hide"
            onClick={() => home.run('hidden')}
          >
            {t('ui.hideHome')}
          </Button>
          <Button
            variant="secondary"
            size="sm"
            testId="navbar-home-auto"
            onClick={() => home.run('auto')}
          >
            {t('ui.autoHome')}
          </Button>
          <Button variant="ghost" size="sm" testId="navbar-reset" onClick={reset.run}>
            {t('ui.reset')}
          </Button>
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
          <Button testId="tabbar-show" onClick={() => visible.run(true)}>
            {t('ui.showTabbar')}
          </Button>,
          <Button variant="secondary" testId="tabbar-hide" onClick={() => visible.run(false)}>
            {t('ui.hideTabbar')}
          </Button>,
        )}
        <Field testId="tabbar-item-text" label={t('ui.updateTab1Text')} bind={itemText} placeholder={t('ui.enterNewText')} />
        <Button testId="tabbar-item-update" onClick={() => patch({ label: itemText.value })}>
          {t('ui.update')}
        </Button>
      </Section>
      <Section title={t('ui.redDotControls')} description={t('ui.showOrHideThe2')}>
        {pair(
          <Button variant="destructive" testId="tabbar-reddot-show" onClick={() => patch({ badge: true })}>
            {t('ui.showRedDot')}
          </Button>,
          <Button variant="secondary" testId="tabbar-reddot-hide" onClick={() => patch({ badge: null })}>
            {t('ui.hideRedDot')}
          </Button>,
        )}
      </Section>
      <Section title={t('ui.badgeControls')} description={t('ui.setOrRemoveThe')}>
        <Field testId="tabbar-badge-input" label={t('ui.badgeText')} bind={badge} placeholder={t('ui.enterBadgeText')} />
        {pair(
          <Button testId="tabbar-badge-set" onClick={() => patch({ badge: badge.value })}>
            {t('ui.setBadge')}
          </Button>,
          <Button variant="secondary" testId="tabbar-badge-clear" onClick={() => patch({ badge: null })}>
            {t('ui.removeBadge')}
          </Button>,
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
  return (
    <page data-testid="ui-page" title={data.navTitle ?? t('title.ui')} data-instance-tag={String(data.instanceTag)} className="bg-canvas text-text">
      <scroll data-testid="page-scroll" className="grow basis-0">
        <view className="w-full max-w-3xl self-center px-4 pt-5 pb-10 gap-4">
          <ErrorState testId="ui-chrome-error" error={push.error && errorText(push.error, t('ui.stackFull'))} />
          <Card className="divide-y divide-line">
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
            <InfoList>
              <InfoRow label={t('ui.thisInstance')} value={`#${data.instanceTag || '-'}`} testId="lifecycle-instance-tag" />
              <InfoRow label={t('ui.previousInstance')} value={`#${data.previousInstanceTag || '-'}`} testId="lifecycle-previous-tag" />
            </InfoList>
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
            <Button testId="lifecycle-open-popup" onClick={() => popup.set(true)}>
              {t('ui.openViewPopup')}
            </Button>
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
          <Card className="w-full max-w-xs px-5 py-6 gap-4 shadow-xl">
            <text className="text-base font-semibold text-center">{t('ui.viewPopup')}</text>
            <text className="text-xs text-muted text-center">
              {t('ui.leaveThisPageWith')}
            </text>
            <Button variant="secondary" testId="lifecycle-popup-close" onClick={() => popup.set(false)}>
              {t('ui.close')}
            </Button>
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
            testId={`${testId}-${option.value}`}
            disabled={disabled}
            onClick={() => onSelect(option.value)}
          >
            {option.label}
          </Button>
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
      : opening.error ?? close.error;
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
          <Field testId="surface-width" label={t('ui.widthPxOr')} bind={width} placeholder={t('ui.widthPxOr2')} />
          <Field testId="surface-height" label={t('ui.heightPxOr')} bind={height} placeholder={t('ui.heightPxOr2')} />
        </view>
        {attempted.value && !!sizeError && (
          <text data-testid="size-error" className="text-xs text-danger">
            {sizeError}
          </text>
        )}
        <Button testId="open-surface" data={{ 'data-surface-width': width.value, 'data-surface-height': height.value }} disabled={active} onClick={open}>{active ? t('ui.surfaceOpen') : t('ui.openSurface')}</Button>
        <text className="text-xs text-muted">{t('ui.placementAppliesOnOpen')}</text>
        {active && (
          <view className="grid gap-2 grid-cols-3">
            <Button size="sm" testId="surface-parent-show" disabled={visible} onClick={show.run}>
              {t('ui.show')}
            </Button>
            <Button size="sm" variant="secondary" testId="surface-parent-hide" disabled={!visible} onClick={hide.run}>
              {t('ui.hide')}
            </Button>
            <Button size="sm" variant="destructive" testId="surface-parent-close" onClick={close.run}>
              {t('ui.close')}
            </Button>
          </view>
        )}
        <ErrorState testId="surface-error" error={failure} />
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
