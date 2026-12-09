import { t, type MessageKey } from '@lingxia/view';
import { PageSection } from '../components/Layout';

// Colors are theme roles, so each sample follows the appearance; no value is written here.

interface Swatch {
  role: string;
  use: MessageKey;
  /** The sample's classes: the role as a fill, or as text or a border on the surface. */
  sample: string;
  /** Text drawn on the sample, in the role that belongs on it. */
  ink?: string;
  /** Drawn as a veil over light and dark squares, top half bare for comparison. */
  isVeil?: boolean;
}

const groups: { title: MessageKey; note?: MessageKey; swatches: Swatch[] }[] = [
  {
    title: 'content.color.surfaces',
    swatches: [
      { role: 'canvas', use: 'content.color.canvasUse', sample: 'bg-canvas', ink: 'text-text' },
      { role: 'surface', use: 'content.color.surfaceUse', sample: 'bg-surface', ink: 'text-text' },
      { role: 'surface-raised', use: 'content.color.surfaceRaisedUse', sample: 'bg-surface-raised', ink: 'text-text' },
      { role: 'surface-overlay', use: 'content.color.surfaceOverlayUse', sample: 'bg-surface-overlay', ink: 'text-text' },
      { role: 'surface-sunken', use: 'content.color.surfaceSunkenUse', sample: 'bg-surface-sunken', ink: 'text-text' },
      { role: 'scrim', use: 'content.color.scrimUse', sample: 'bg-scrim', isVeil: true },
    ],
  },
  {
    title: 'content.color.text',
    swatches: [
      { role: 'text', use: 'content.color.textUse', sample: 'bg-surface', ink: 'text-text' },
      { role: 'text-muted', use: 'content.color.textMutedUse', sample: 'bg-surface', ink: 'text-muted' },
      { role: 'text-faint', use: 'content.color.textFaintUse', sample: 'bg-surface', ink: 'text-faint' },
      { role: 'selection', use: 'content.color.selectionUse', sample: 'bg-selection', ink: 'text-text' },
    ],
  },
  {
    title: 'content.color.lines',
    swatches: [
      { role: 'line', use: 'content.color.lineUse', sample: 'bg-surface border-2 border-line' },
      { role: 'line-strong', use: 'content.color.lineStrongUse', sample: 'bg-surface border-2 border-line-strong' },
      { role: 'focus', use: 'content.color.focusUse', sample: 'bg-surface border-2 border-focus' },
    ],
  },
  {
    title: 'content.color.accent',
    swatches: [
      { role: 'accent', use: 'content.color.accentUse', sample: 'bg-accent', ink: 'text-on-accent' },
      { role: 'accent-solid', use: 'content.color.accentSolidUse', sample: 'bg-accent-solid', ink: 'text-on-accent-solid' },
      { role: 'accent-soft', use: 'content.color.accentSoftUse', sample: 'bg-accent-soft', ink: 'text-on-accent-soft' },
      { role: 'knob', use: 'content.color.knobUse', sample: 'bg-accent-solid', ink: 'text-knob' },
    ],
  },
  {
    title: 'content.color.status',
    note: 'content.color.statusNote',
    swatches: [
      { role: 'danger', use: 'content.color.dangerUse', sample: 'bg-danger', ink: 'text-on-danger' },
      { role: 'danger-solid', use: 'content.color.dangerSolidUse', sample: 'bg-danger-solid', ink: 'text-on-danger-solid' },
      { role: 'danger-mark', use: 'content.color.dangerMarkUse', sample: 'bg-danger-mark' },
      { role: 'danger-soft', use: 'content.color.dangerSoftUse', sample: 'bg-danger-soft', ink: 'text-text' },
      { role: 'warning', use: 'content.color.warningUse', sample: 'bg-warning', ink: 'text-on-warning' },
      { role: 'warning-mark', use: 'content.color.warningMarkUse', sample: 'bg-warning-mark' },
      { role: 'warning-soft', use: 'content.color.warningSoftUse', sample: 'bg-warning-soft', ink: 'text-text' },
      { role: 'success', use: 'content.color.successUse', sample: 'bg-success', ink: 'text-on-success' },
      { role: 'success-mark', use: 'content.color.successMarkUse', sample: 'bg-success-mark' },
      { role: 'success-soft', use: 'content.color.successSoftUse', sample: 'bg-success-soft', ink: 'text-text' },
    ],
  },
];

// Named by the gallery's own theme file (gallery/theme.json), as an app names its colors in its theme.
const appColors: Swatch[] = [
  { role: 'trail', use: 'content.color.trailUse', sample: 'bg-surface-sunken border-4 border-trail' },
  { role: 'climb', use: 'content.color.climbUse', sample: 'bg-surface', ink: 'text-climb' },
  { role: 'sunrise', use: 'content.color.sunriseUse', sample: 'bg-sunrise', ink: 'text-on-sunrise' },
  { role: 'dusk', use: 'content.color.duskUse', sample: 'bg-dusk', ink: 'text-on-dusk' },
];

const series = ['bg-chart-1', 'bg-chart-2', 'bg-chart-3', 'bg-chart-4', 'bg-chart-5'];

/** A checker of surface and text squares; the scrim covers its lower half, so it reads as a veil. */
function Veil({ sample }: { sample: string }) {
  return (
    <view className="relative size-11 overflow-hidden rounded-control border border-line">
      <view className="grow flex-row">
        <view className="grow basis-0 bg-surface" />
        <view className="grow basis-0 bg-text" />
      </view>
      <view className="grow flex-row">
        <view className="grow basis-0 bg-text" />
        <view className="grow basis-0 bg-surface" />
      </view>
      <view className={`absolute inset-x-0 bottom-0 h-1/2 ${sample}`} />
    </view>
  );
}

function SwatchRow({ swatch }: { swatch: Swatch }) {
  return (
    <view className="flex-row items-center gap-3 px-4 py-3">
      {swatch.isVeil ? (
        <Veil sample={swatch.sample} />
      ) : (
        <view className={`size-11 shrink-0 items-center justify-center rounded-control border border-line ${swatch.sample}`}>
          {swatch.ink !== undefined && <text translate="no" className={`text-body font-semibold ${swatch.ink}`}>Aa</text>}
        </view>
      )}
      <view className="grow shrink min-w-0 gap-0.5">
        <text translate="no" className="text-body font-medium text-text">{swatch.role}</text>
        <text className="text-footnote text-muted">{t(swatch.use)}</text>
      </view>
    </view>
  );
}

export function Content() {
  return (
    <>
      <text className="text-body text-muted">{t('content.color.lead')}</text>
      {groups.map(group => (
        <PageSection key={group.title} title={t(group.title)}>
          {group.note !== undefined && <text className="text-footnote text-muted">{t(group.note)}</text>}
          <view className="rounded-container border border-line bg-surface divide-y divide-line">
            {group.swatches.map(swatch => <SwatchRow key={swatch.role} swatch={swatch} />)}
          </view>
        </PageSection>
      ))}
      <PageSection title={t('content.color.appColors')}>
        <text className="text-footnote text-muted">{t('content.color.appColorsNote')}</text>
        <view className="rounded-container border border-line bg-surface divide-y divide-line">
          {appColors.map(swatch => <SwatchRow key={swatch.role} swatch={swatch} />)}
          <view className="gap-2 px-4 py-3">
            <view className="h-14 justify-center rounded-control bg-linear-to-r from-sunrise to-dusk px-4">
              <text className="text-body font-semibold text-on-sunrise">{t('content.color.goldenHour')}</text>
            </view>
            <view className="gap-0.5">
              <text translate="no" className="text-body font-medium text-text">sunrise to dusk</text>
              <text className="text-footnote text-muted">{t('content.color.gradientNote')}</text>
            </view>
          </view>
        </view>
      </PageSection>
      <PageSection title={t('content.color.data')}>
        <view className="gap-2">
          <view className="flex-row gap-1.5">
            {series.map(fill => <view key={fill} className={`grow basis-0 h-11 rounded-control ${fill}`} />)}
          </view>
          <text className="text-footnote text-muted">{t('content.color.dataNote')}</text>
        </view>
      </PageSection>
    </>
  );
}
