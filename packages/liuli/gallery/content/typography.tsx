import { t, type MessageKey } from '@lingxia/view';
import { PageSection, Stage } from '../components/Layout';

// A step's name is its class (text-display), so it stays as written; its words are keys, worded while rendering.
const scale: { name: string; size: string; weight: MessageKey; className: string; sample: MessageKey }[] = [
  { name: 'Display', size: '28/34', weight: 'content.typography.semibold', className: 'text-display font-semibold tracking-tight', sample: 'content.typography.displaySample' },
  { name: 'Title', size: '20/28', weight: 'content.typography.semibold', className: 'text-title font-semibold tracking-tight', sample: 'content.typography.titleSample' },
  { name: 'Callout', size: '17/24', weight: 'content.typography.medium', className: 'text-callout font-medium', sample: 'content.typography.calloutSample' },
  { name: 'Body', size: '15/22', weight: 'content.typography.regular', className: 'text-body', sample: 'content.typography.bodySample' },
  { name: 'Footnote', size: '13/18', weight: 'content.typography.regular', className: 'text-footnote', sample: 'content.typography.footnoteSample' },
  { name: 'Caption', size: '12/16', weight: 'content.typography.medium', className: 'text-caption font-medium', sample: 'content.typography.captionSample' },
];

const weights: { name: MessageKey; value: string; className: string; use: MessageKey }[] = [
  { name: 'content.typography.regular', value: '400', className: 'font-normal', use: 'content.typography.regularUse' },
  { name: 'content.typography.medium', value: '500', className: 'font-medium', use: 'content.typography.mediumUse' },
  { name: 'content.typography.semibold', value: '600', className: 'font-semibold', use: 'content.typography.semiboldUse' },
];

const inks: { name: string; className: string; sample: MessageKey }[] = [
  { name: 'text', className: 'text-text', sample: 'content.typography.textSample' },
  { name: 'text-muted', className: 'text-muted', sample: 'content.typography.textMutedSample' },
  { name: 'text-faint', className: 'text-faint', sample: 'content.typography.textFaintSample' },
];

const fontSample = [
  '@font-face {',
  '  font-family: "Brand Sans";',
  '  src: url("../public/brand.ttf");',
  '}',
  '@theme {',
  '  --font-sans: "Brand Sans";',
  '}',
  '',
  '<page className="font-sans">…</page>',
].join('\n');

export function Content() {
  return (
    <>
      <text className="text-body text-muted">{t('content.typography.lead')}</text>
      <PageSection title={t('content.typography.scale')}>
        <view className="rounded-container border border-line bg-surface divide-y divide-line">
          {scale.map(step => (
            <view key={step.name} className="gap-1 px-4 py-4">
              <text className={`text-text ${step.className}`}>{t(step.sample)}</text>
              <text className="text-footnote text-muted">{`${step.name} · ${step.size} · ${t(step.weight)}`}</text>
            </view>
          ))}
        </view>
      </PageSection>
      <PageSection title={t('content.typography.weights')}>
        <Stage caption={t('content.typography.weightsCaption')}>
          {weights.map(weight => (
            <view key={weight.value} className="flex-row items-baseline justify-between gap-3">
              <text className={`text-callout text-text ${weight.className}`}>{`${t(weight.name)} · ${weight.value}`}</text>
              <text className="text-footnote text-muted">{t(weight.use)}</text>
            </view>
          ))}
        </Stage>
      </PageSection>
      <PageSection title={t('content.typography.textColour')}>
        <Stage caption={t('content.typography.textColourCaption')}>
          {inks.map(ink => (
            <view key={ink.name} className="gap-0.5">
              <text className={`text-body ${ink.className}`}>{t(ink.sample)}</text>
              <text translate="no" className="text-caption text-faint">{ink.name}</text>
            </view>
          ))}
        </Stage>
      </PageSection>
      <PageSection title={t('content.typography.ownTypeface')}>
        <Stage caption={t('content.typography.ownTypefaceCaption')}>
          <text className="text-body text-text">{t('content.typography.ownTypefaceHow')}</text>
          <view className="rounded-control bg-surface-sunken p-3">
            <text translate="no" className="whitespace-pre-wrap font-mono text-caption text-text">{fontSample}</text>
          </view>
        </Stage>
      </PageSection>
    </>
  );
}
