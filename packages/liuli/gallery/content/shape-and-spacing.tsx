import { t, type MessageKey } from '@lingxia/view';
import { DensityProvider } from '@liulidesign/core/density';
import { Held, Said } from '@liulidesign/core/internal/example';
import { Item, ItemList } from '@liulidesign/core/Item';
import { Select } from '@liulidesign/core/Select';
import { TextInput } from '@liulidesign/core/TextInput';
import { PageSection, Stage, StageGrid } from '../components/Layout';

// Every number on this page is a token from tokens.css or Tailwind's 4-point step.

const corners: { name: MessageKey; value: string | { key: MessageKey }; shape: string; inner?: string }[] = [
  { name: 'content.shapeAndSpacing.checkbox', value: '6', shape: 'size-10 rounded-checkbox' },
  { name: 'content.shapeAndSpacing.control', value: { key: 'content.shapeAndSpacing.controlValue' }, shape: 'h-10 rounded-control p-0.5', inner: 'grow w-1/2 rounded-segment border border-line bg-surface' },
  { name: 'content.shapeAndSpacing.container', value: '14', shape: 'h-16 rounded-container' },
  { name: 'content.motion.dialog', value: '20', shape: 'h-20 rounded-dialog' },
];

const heights: { name: MessageKey; value: string; bar: string }[] = [
  { name: 'content.shapeAndSpacing.small', value: '32', bar: 'h-control-sm' },
  { name: 'content.shapeAndSpacing.medium', value: '40', bar: 'h-control-md' },
  { name: 'content.shapeAndSpacing.large', value: '48', bar: 'h-control-lg' },
];

const steps = [
  { step: '1', px: '4', bar: 'w-1' },
  { step: '1.5', px: '6', bar: 'w-1.5' },
  { step: '2', px: '8', bar: 'w-2' },
  { step: '3', px: '12', bar: 'w-3' },
  { step: '4', px: '16', bar: 'w-4' },
  { step: '5', px: '20', bar: 'w-5' },
  { step: '6', px: '24', bar: 'w-6' },
  { step: '8', px: '32', bar: 'w-8' },
  { step: '10', px: '40', bar: 'w-10' },
];

const rhythm = () => [
  { name: t('content.shapeAndSpacing.pageGutter'), value: '16' },
  { name: t('content.shapeAndSpacing.betweenSections'), value: '32' },
  { name: t('content.shapeAndSpacing.insideCard'), value: '20' },
  { name: t('content.shapeAndSpacing.betweenControls'), value: '12' },
  { name: t('content.shapeAndSpacing.labelToControl'), value: '8' },
  { name: t('content.shapeAndSpacing.controlToHelp'), value: '6' },
];

const roles = () => [{ value: 'editor', label: t('content.shapeAndSpacing.editor') }, { value: 'viewer', label: t('content.shapeAndSpacing.viewer') }];

/** The same short form and list, for the density comparison; ids keep the two copies apart. */
function Sample({ id }: { id: string }) {
  return (
    <Said>
      {say => (
        <view className="gap-4">
          <Held value="Ana Lima">{(name, set) => <TextInput label={t('content.shapeAndSpacing.name')} value={name} onChange={set} data-testid={`${id}-name`} />}</Held>
          <Held value={'editor' as string | null}>{(role, set) => <Select label={t('content.shapeAndSpacing.role')} value={role} onChange={set} items={roles()} data-testid={`${id}-role`} />}</Held>
          <ItemList label={t('content.shapeAndSpacing.members')}>
            <Item label="Kai Chen" description={t('content.shapeAndSpacing.editor')} hasChevron onClick={() => say(t('content.shapeAndSpacing.opened', { name: 'Kai Chen' }))} data-testid={`${id}-row`} />
            <Item label="Mira Patel" description={t('content.shapeAndSpacing.viewer')} hasChevron onClick={() => say(t('content.shapeAndSpacing.opened', { name: 'Mira Patel' }))} />
          </ItemList>
        </view>
      )}
    </Said>
  );
}

export function Content() {
  return (
    <>
      <text className="text-body text-muted">{t('content.shapeAndSpacing.lead')}</text>
      <PageSection title={t('content.shapeAndSpacing.corners')}>
        <StageGrid>
          {corners.map(corner => (
            <Stage key={corner.name} caption={`${t(corner.name)} · ${typeof corner.value === 'string' ? corner.value : t(corner.value.key)}`}>
              <view className={`border border-line bg-accent-soft ${corner.shape}`}>
                {corner.inner !== undefined && <view className={corner.inner} />}
              </view>
            </Stage>
          ))}
        </StageGrid>
      </PageSection>
      <PageSection title={t('content.shapeAndSpacing.controlHeights')}>
        <Stage caption={t('content.shapeAndSpacing.controlHeightsCaption')}>
          <view className="gap-3">
            {heights.map(height => (
              <view key={height.name} className={`flex-row items-center justify-between rounded-control border border-line-strong px-4 ${height.bar}`}>
                <text className="text-body text-text">{t(height.name)}</text>
                <text className="text-footnote text-muted">{height.value}</text>
              </view>
            ))}
          </view>
        </Stage>
      </PageSection>
      <PageSection title={t('content.shapeAndSpacing.spacingSteps')}>
        <Stage caption={t('content.shapeAndSpacing.spacingStepsCaption')}>
          {steps.map(step => (
            <view key={step.step} className="flex-row items-center gap-3">
              <text className="w-8 text-footnote text-muted">{step.step}</text>
              <view className={`h-3 rounded-sm bg-accent ${step.bar}`} />
              <text className="text-footnote text-text">{step.px}</text>
            </view>
          ))}
        </Stage>
      </PageSection>
      <PageSection title={t('content.shapeAndSpacing.focus')}>
        <text className="text-body text-muted">{t('content.shapeAndSpacing.focusLead')}</text>
        <StageGrid>
          <Stage caption={t('content.shapeAndSpacing.focusRow')}>
            <view className="-mx-2 h-control-md flex-row items-center rounded-control bg-text/7 px-2">
              <text className="text-body text-text">{t('content.shapeAndSpacing.notifications')}</text>
            </view>
          </Stage>
          <Stage caption={t('content.shapeAndSpacing.focusBox')}>
            <view className="min-h-control-md items-center justify-center rounded-control border border-line-strong ring-2 ring-focus ring-offset-2">
              <text className="text-body text-text">{t('content.motion.save')}</text>
            </view>
          </Stage>
        </StageGrid>
      </PageSection>
      <PageSection title={t('content.shapeAndSpacing.density')}>
        <Stage caption={t('content.shapeAndSpacing.comfortable')}>
          <Sample id="comfortable" />
        </Stage>
        <Stage caption={t('content.shapeAndSpacing.compact')}>
          <DensityProvider value="compact">
            <Sample id="compact" />
          </DensityProvider>
        </Stage>
      </PageSection>
      <PageSection title={t('content.shapeAndSpacing.rhythm')}>
        <view className="rounded-container border border-line bg-surface divide-y divide-line">
          {rhythm().map(entry => (
            <view key={entry.name} className="flex-row items-center justify-between gap-3 px-4 py-3">
              <text className="text-body text-text">{entry.name}</text>
              <text className="text-body text-muted">{entry.value}</text>
            </view>
          ))}
        </view>
      </PageSection>
    </>
  );
}
