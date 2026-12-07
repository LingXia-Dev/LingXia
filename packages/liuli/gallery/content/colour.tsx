import { t, type MessageKey } from '@lingxia/view';
import { PageSection } from '../components/Layout';

// Colours are theme roles, so each sample follows the appearance; no value is written here.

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
    title: 'content.colour.surfaces',
    swatches: [
      { role: 'canvas', use: 'content.colour.canvasUse', sample: 'bg-canvas', ink: 'text-text' },
      { role: 'surface', use: 'content.colour.surfaceUse', sample: 'bg-surface', ink: 'text-text' },
      { role: 'surface-raised', use: 'content.colour.surfaceRaisedUse', sample: 'bg-surface-raised', ink: 'text-text' },
      { role: 'surface-overlay', use: 'content.colour.surfaceOverlayUse', sample: 'bg-surface-overlay', ink: 'text-text' },
      { role: 'surface-sunken', use: 'content.colour.surfaceSunkenUse', sample: 'bg-surface-sunken', ink: 'text-text' },
      { role: 'scrim', use: 'content.colour.scrimUse', sample: 'bg-scrim', isVeil: true },
    ],
  },
  {
    title: 'content.colour.text',
    swatches: [
      { role: 'text', use: 'content.colour.textUse', sample: 'bg-surface', ink: 'text-text' },
      { role: 'text-muted', use: 'content.colour.textMutedUse', sample: 'bg-surface', ink: 'text-muted' },
      { role: 'text-faint', use: 'content.colour.textFaintUse', sample: 'bg-surface', ink: 'text-faint' },
      { role: 'selection', use: 'content.colour.selectionUse', sample: 'bg-selection', ink: 'text-text' },
    ],
  },
  {
    title: 'content.colour.lines',
    swatches: [
      { role: 'line', use: 'content.colour.lineUse', sample: 'bg-surface border-2 border-line' },
      { role: 'line-strong', use: 'content.colour.lineStrongUse', sample: 'bg-surface border-2 border-line-strong' },
      { role: 'focus', use: 'content.colour.focusUse', sample: 'bg-surface border-2 border-focus' },
    ],
  },
  {
    title: 'content.colour.accent',
    swatches: [
      { role: 'accent', use: 'content.colour.accentUse', sample: 'bg-accent', ink: 'text-on-accent' },
      { role: 'accent-solid', use: 'content.colour.accentSolidUse', sample: 'bg-accent-solid', ink: 'text-on-accent-solid' },
      { role: 'accent-soft', use: 'content.colour.accentSoftUse', sample: 'bg-accent-soft', ink: 'text-on-accent-soft' },
      { role: 'knob', use: 'content.colour.knobUse', sample: 'bg-accent-solid', ink: 'text-knob' },
    ],
  },
  {
    title: 'content.colour.status',
    note: 'content.colour.statusNote',
    swatches: [
      { role: 'danger', use: 'content.colour.dangerUse', sample: 'bg-danger', ink: 'text-on-danger' },
      { role: 'danger-solid', use: 'content.colour.dangerSolidUse', sample: 'bg-danger-solid', ink: 'text-on-danger-solid' },
      { role: 'danger-mark', use: 'content.colour.dangerMarkUse', sample: 'bg-danger-mark' },
      { role: 'danger-soft', use: 'content.colour.dangerSoftUse', sample: 'bg-danger-soft', ink: 'text-text' },
      { role: 'warning', use: 'content.colour.warningUse', sample: 'bg-warning', ink: 'text-on-warning' },
      { role: 'warning-mark', use: 'content.colour.warningMarkUse', sample: 'bg-warning-mark' },
      { role: 'warning-soft', use: 'content.colour.warningSoftUse', sample: 'bg-warning-soft', ink: 'text-text' },
      { role: 'success', use: 'content.colour.successUse', sample: 'bg-success', ink: 'text-on-success' },
      { role: 'success-mark', use: 'content.colour.successMarkUse', sample: 'bg-success-mark' },
      { role: 'success-soft', use: 'content.colour.successSoftUse', sample: 'bg-success-soft', ink: 'text-text' },
    ],
  },
];

// Named by the gallery's own theme file (gallery/theme.json), as an app names its colours in its theme.
const appColours: Swatch[] = [
  { role: 'trail', use: 'content.colour.trailUse', sample: 'bg-surface-sunken border-4 border-trail' },
  { role: 'climb', use: 'content.colour.climbUse', sample: 'bg-surface', ink: 'text-climb' },
  { role: 'sunrise', use: 'content.colour.sunriseUse', sample: 'bg-sunrise', ink: 'text-on-sunrise' },
  { role: 'dusk', use: 'content.colour.duskUse', sample: 'bg-dusk', ink: 'text-on-dusk' },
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
      <text className="text-body text-muted">{t('content.colour.lead')}</text>
      {groups.map(group => (
        <PageSection key={group.title} title={t(group.title)}>
          {group.note !== undefined && <text className="text-footnote text-muted">{t(group.note)}</text>}
          <view className="rounded-container border border-line bg-surface divide-y divide-line">
            {group.swatches.map(swatch => <SwatchRow key={swatch.role} swatch={swatch} />)}
          </view>
        </PageSection>
      ))}
      <PageSection title={t('content.colour.appColours')}>
        <text className="text-footnote text-muted">{t('content.colour.appColoursNote')}</text>
        <view className="rounded-container border border-line bg-surface divide-y divide-line">
          {appColours.map(swatch => <SwatchRow key={swatch.role} swatch={swatch} />)}
          <view className="gap-2 px-4 py-3">
            <view className="h-14 justify-center rounded-control bg-linear-to-r from-sunrise to-dusk px-4">
              <text className="text-body font-semibold text-on-sunrise">{t('content.colour.goldenHour')}</text>
            </view>
            <view className="gap-0.5">
              <text translate="no" className="text-body font-medium text-text">sunrise to dusk</text>
              <text className="text-footnote text-muted">{t('content.colour.gradientNote')}</text>
            </view>
          </view>
        </view>
      </PageSection>
      <PageSection title={t('content.colour.data')}>
        <view className="gap-2">
          <view className="flex-row gap-1.5">
            {series.map(fill => <view key={fill} className={`grow basis-0 h-11 rounded-control ${fill}`} />)}
          </view>
          <text className="text-footnote text-muted">{t('content.colour.dataNote')}</text>
        </view>
      </PageSection>
    </>
  );
}
