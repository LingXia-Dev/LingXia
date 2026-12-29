import { cx, t, useLocal, type Child } from '@lingxia/view';
import {
  ActionSheet,
  Button,
  ButtonGroup,
  Card,
  Combobox,
  CommandPalette,
  Dialog,
  IconButton,
  Menu,
  Popover,
  SearchField,
  SegmentedControl,
  Select,
  Slider,
  Switch,
  ToggleButton,
  TopBar,
} from '@liulidesign/core';
import { PageSection } from '../components/Layout';

type GlassVariant = 'clear' | 'regular' | 'prominent';

function Backdrop({ children }: { children: Child }) {
  return (
    <view className="relative overflow-hidden rounded-container bg-gradient-to-br from-accent/45 via-info/35 to-hue-6/45 p-4 gap-4">
      <view aria-hidden className="absolute -top-12 -start-10 size-44 rounded-full bg-hue-3/45" />
      <view aria-hidden className="absolute -bottom-14 -end-8 size-48 rounded-full bg-hue-7/45" />
      <view aria-hidden className="absolute top-1/3 end-1/4 size-32 rounded-full bg-hue-5/40" />
      {children}
    </view>
  );
}

const scrollCards = [
  { id: 'tahoe', title: 'Lake Tahoe', sub: 'Alpine Lake · 1,897 m', bg: 'bg-gradient-to-r from-accent/70 via-info/60 to-hue-3/65' },
  { id: 'bigsur', title: 'Big Sur', sub: 'Coast · Highway 1', bg: 'bg-gradient-to-r from-hue-7/70 via-hue-6/60 to-warning/65' },
  { id: 'yosemite', title: 'Yosemite', sub: 'Granite · Half Dome', bg: 'bg-gradient-to-r from-hue-4/70 via-success/55 to-info/65' },
  { id: 'monterey', title: 'Monterey', sub: 'Bay · Pacific', bg: 'bg-gradient-to-r from-hue-8/70 via-accent/60 to-hue-2/65' },
  { id: 'sonoma', title: 'Sonoma', sub: 'Golden Horizon · Valley', bg: 'bg-gradient-to-r from-warning/70 via-hue-6/60 to-danger/55' },
  { id: 'sequoia', title: 'Sequoia', sub: 'Canopy Light · Sierra', bg: 'bg-gradient-to-r from-success/65 via-hue-3/60 to-accent/65' },
] as const;

function DepthSlider() {
  const depth = useLocal(64);
  return (
    <Slider
      label={t('content.liquidGlass.refractionSlider')}
      valueLabel={`${depth.value}%`}
      hasValueBubble
      bind={depth}
      data-testid="lg-slider"
    />
  );
}

function FloatingExamples() {
  const tier = useLocal<GlassVariant>('regular');
  const favorite = useLocal(false);
  const playing = useLocal(false);
  const dialogOpen = useLocal(false);
  const sheetOpen = useLocal(false);
  const paletteOpen = useLocal(false);
  const query = useLocal('');
  const lastAction = useLocal('');
  const setPlaying = (next: boolean) => {
    playing.set(next);
    lastAction.set(next ? t('content.liquidGlass.played') : t('content.liquidGlass.paused'));
  };

  return (
    <>
      <text className="text-body text-muted">{t('content.liquidGlass.lead')}</text>

      <PageSection title={t('content.liquidGlass.liveScroll')}>
        <view className="relative h-80 overflow-hidden rounded-container border border-line bg-canvas">
          <scroll className="h-80">
            <view className="gap-3 px-3 pt-16 pb-20">
              {scrollCards.map(card => (
                <view key={card.id} className={`rounded-container overflow-hidden ${card.bg}`}>
                  <view className="bg-media/85 px-4 pt-8 pb-6 gap-1">
                    <text translate="no" className="text-callout font-semibold text-on-media">{card.title}</text>
                    <text translate="no" className="text-footnote text-on-media">{card.sub}</text>
                  </view>
                </view>
              ))}
            </view>
          </scroll>

          <view className="absolute inset-x-2 top-2">
            <TopBar
              heading={t('content.liquidGlass.barHeading')}
              glass
              endContent={
                <Button
                  label={t('content.liquidGlass.edit')}
                  variant="ghost"
                  size="sm"
                  onClick={() => lastAction.set(t('content.liquidGlass.edited'))}
                />
              }
            />
          </view>

          <view className="absolute inset-x-3 bottom-3 flex-row items-center justify-between gap-2">
            <ButtonGroup label={t('content.liquidGlass.toolbarLabel')} variant="glass">
              <Button
                label={playing.value ? t('content.liquidGlass.pause') : t('content.liquidGlass.play')}
                startIcon={playing.value ? 'pause' : 'play'}
                size="sm"
                onClick={() => setPlaying(!playing.value)}
              />
              <ToggleButton
                label={t('content.liquidGlass.favorite')}
                icon="star"
                size="sm"
                bind={favorite}
              />
              <IconButton
                label={t('content.liquidGlass.share')}
                icon="share"
                size="sm"
                onClick={() => lastAction.set(t('content.liquidGlass.shared'))}
              />
            </ButtonGroup>
            <IconButton
              label={t('content.liquidGlass.openPalette')}
              icon="search"
              variant="glass-prominent"
              size="sm"
              onClick={() => paletteOpen.set(true)}
            />
          </view>
        </view>
        {lastAction.value !== '' && (
          <text className="text-footnote text-muted">{lastAction.value}</text>
        )}
      </PageSection>

      <PageSection title={t('content.liquidGlass.materials')}>
        <Backdrop>
          <SegmentedControl
            label={t('content.liquidGlass.tierLabel')}
            bind={tier}
            items={[
              { value: 'clear', label: t('content.liquidGlass.clear') },
              { value: 'regular', label: t('content.liquidGlass.regular') },
              { value: 'prominent', label: t('content.liquidGlass.prominent') },
            ]}
          />
          {tier.value === 'clear' ? (
            <view className="relative h-48 overflow-hidden rounded-container items-center justify-end p-4">
              <image src="public/photos/photo-1.png" alt="" className="absolute inset-0 size-full object-cover" />
              <view aria-hidden className="absolute inset-0 bg-media/50" />
              <button
                className="glass-clear rounded-full px-5 min-h-11 justify-center text-on-media font-semibold"
                onClick={() => paletteOpen.set(true)}
              >
                {t('content.liquidGlass.openPalette')}
              </button>
            </view>
          ) : (
            <>
              <SearchField
                glass
                label={t('content.liquidGlass.searchLabel')}
                labelHidden
                placeholder={t('content.liquidGlass.palettePlaceholder')}
                bind={query}
              />
              <button
                className={cx('self-center rounded-full px-5 min-h-11 justify-center', tier.value === 'prominent' ? 'text-on-accent' : 'text-text')}
                style={{ glass: tier.value }}
                onClick={() => paletteOpen.set(true)}
              >
                {t('content.liquidGlass.openPalette')}
              </button>
            </>
          )}
        </Backdrop>
        <Card variant="outlined">
          <text className="text-callout font-semibold text-text">
            {tier.value === 'clear'
              ? t('content.liquidGlass.clearTitle')
              : tier.value === 'prominent'
                ? t('content.liquidGlass.prominentTitle')
                : t('content.liquidGlass.regularTitle')}
          </text>
          <text className="text-footnote text-muted">
            {tier.value === 'clear'
              ? t('content.liquidGlass.clearUse')
              : tier.value === 'prominent'
                ? t('content.liquidGlass.prominentUse')
                : t('content.liquidGlass.regularUse')}
          </text>
        </Card>
      </PageSection>

      <PageSection title={t('content.liquidGlass.overlays')}>
        <Backdrop>
          <view className="flex-row flex-wrap items-center gap-3">
            <Popover
              glass
              title={t('content.liquidGlass.popoverTitle')}
              content={
                <text className="text-footnote font-medium text-text">
                  {t('content.liquidGlass.popoverBody')}
                </text>
              }
            >
              <Button label={t('content.liquidGlass.openPopover')} variant="glass" />
            </Popover>

            <Menu
              label={t('content.liquidGlass.menuLabel')}
              items={[
                { id: 'duplicate', label: t('content.liquidGlass.duplicate'), icon: 'copy', onClick: () => lastAction.set(t('content.liquidGlass.duplicated')) },
                { id: 'share', label: t('content.liquidGlass.share'), icon: 'share', onClick: () => lastAction.set(t('content.liquidGlass.shared')) },
              ]}
            >
              <Button label={t('content.liquidGlass.openMenu')} variant="glass" endIcon="chevron-down" />
            </Menu>

            <Button
              label={t('content.liquidGlass.openDialog')}
              variant="glass"
              onClick={() => dialogOpen.set(true)}
            />

            <Button
              label={t('content.liquidGlass.openSheet')}
              variant="glass"
              onClick={() => sheetOpen.set(true)}
            />

            <Button
              label={t('content.liquidGlass.openPalette')}
              variant="glass-prominent"
              startIcon="search"
              onClick={() => paletteOpen.set(true)}
            />
          </view>

          <Dialog
            open={dialogOpen.value}
            onOpenChange={open => dialogOpen.set(open)}
            glass
            label={t('content.liquidGlass.dialogTitle')}
            description={t('content.liquidGlass.dialogBody')}
            actions={
              <Button
                label={t('content.liquidGlass.done')}
                variant="primary"
                onClick={() => dialogOpen.set(false)}
              />
            }
          />

          <ActionSheet
            open={sheetOpen.value}
            onOpenChange={open => sheetOpen.set(open)}
            label={t('content.liquidGlass.sheetTitle')}
            items={[
              { id: 'save', label: t('content.liquidGlass.saveCopy'), icon: 'download', onClick: () => lastAction.set(t('content.liquidGlass.saved')) },
              { id: 'share', label: t('content.liquidGlass.share'), icon: 'share', onClick: () => lastAction.set(t('content.liquidGlass.shared')) },
            ]}
          />

          <CommandPalette
            open={paletteOpen.value}
            onOpenChange={open => paletteOpen.set(open)}
            glass
            label={t('content.liquidGlass.openPalette')}
            placeholder={t('content.liquidGlass.palettePlaceholder')}
            groups={[
              {
                label: t('content.liquidGlass.overlays'),
                items: [
                  { id: 'dialog', label: t('content.liquidGlass.openDialog'), icon: 'info' },
                  { id: 'sheet', label: t('content.liquidGlass.openSheet'), icon: 'share' },
                ],
              },
            ]}
            onSelect={id => {
              if (id === 'dialog') dialogOpen.set(true);
              if (id === 'sheet') sheetOpen.set(true);
            }}
          />
        </Backdrop>
      </PageSection>
    </>
  );
}

// Keep slider updates independent of the menu, player and scroll examples.
export function Content() {
  const spatial = useLocal(true);
  const profile = useLocal<string | null>('tahoe');
  const destination = useLocal<string | null>('tahoe');

  return (
    <>
      <FloatingExamples />
      <PageSection title={t('content.liquidGlass.tactileSection')}>
        <Backdrop>
          <Card variant="outlined" padding="md">
            <Switch
              label={t('content.liquidGlass.spatialSwitch')}
              description={t('content.liquidGlass.spatialHint')}
              bind={spatial}
              data-testid="lg-switch"
            />
            <DepthSlider />
            <view className="flex-row flex-wrap gap-3">
              <Select
                label={t('content.liquidGlass.presetSelect')}
                bind={profile}
                className="grow basis-52"
                data-testid="lg-select"
                items={[
                  { value: 'tahoe', label: 'Lake Crystal' },
                  { value: 'coastal', label: 'Big Sur Coast' },
                  { value: 'alpine', label: 'Yosemite Frost' },
                ]}
              />
              <Combobox
                label={t('content.liquidGlass.cityCombobox')}
                placeholder={t('content.liquidGlass.cityPlaceholder')}
                bind={destination}
                className="grow basis-52"
                data-testid="lg-combobox"
                items={[
                  { value: 'tahoe', label: 'Lake Tahoe', description: '1,897 m · Sierra Nevada' },
                  { value: 'bigsur', label: 'Big Sur', description: 'Highway 1 · Pacific Coast' },
                  { value: 'yosemite', label: 'Yosemite Valley', description: 'Granite · Half Dome' },
                  { value: 'monterey', label: 'Monterey Bay', description: 'Coastal Marine Sanctuary' },
                ]}
              />
            </view>
          </Card>
        </Backdrop>
      </PageSection>

      <PageSection title={t('content.liquidGlass.guidelines')}>
        <view className="flex-row flex-wrap gap-3">
          <Card variant="outlined" padding="md" className="grow basis-64">
            <text className="text-body font-semibold text-text">{t('content.liquidGlass.doTitle')}</text>
            <text className="text-footnote text-muted">{t('content.liquidGlass.doBody')}</text>
          </Card>
          <Card variant="outlined" padding="md" className="grow basis-64">
            <text className="text-body font-semibold text-text">{t('content.liquidGlass.dontTitle')}</text>
            <text className="text-footnote text-muted">{t('content.liquidGlass.dontBody')}</text>
          </Card>
        </view>
        <Card variant="sunken" padding="md">
          <text className="text-body font-semibold text-text">{t('content.liquidGlass.adaptationTitle')}</text>
          <text className="text-footnote text-muted">{t('content.liquidGlass.adaptationBody')}</text>
        </Card>
      </PageSection>
    </>
  );
}
