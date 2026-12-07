import { t, useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Dialog } from '@liulidesign/core/Dialog';
import { Menu } from '@liulidesign/core/Menu';
import { Said } from '@liulidesign/core/internal/example';
import { Progress } from '@liulidesign/core/Progress';
import { PageSection, Stage } from '../components/Layout';

// Each demo uses the components' own motion classes; the page adds no timing of its own.

function Press() {
  return (
    <Said>
      {say => (
        <view className="flex-row gap-3">
          <Button label={t('content.motion.save')} variant="primary" width="content" onClick={() => say(t('content.motion.saved'))} data-testid="press-primary" />
          <Button label={t('content.motion.preview')} width="content" onClick={() => say(t('content.motion.openedPreview'))} data-testid="press-secondary" />
        </view>
      )}
    </Said>
  );
}

/** Remounting the panel replays its entrance. */
function Enter() {
  const round = useLocal(0);
  return (
    <view className="gap-4">
      <view key={String(round.value)} data-testid="enter-panel" className="gap-0.5 rounded-container border border-line bg-surface-overlay p-4 shadow-raised transition duration-200 ease-out starting:opacity-0 motion-safe:starting:translate-y-2">
        <text className="text-body font-medium text-text">{t('content.motion.backupFinished')}</text>
        <text className="text-footnote text-muted">{t('content.motion.backupDetail')}</text>
      </view>
      <Button label={t('content.motion.replay')} size="sm" width="content" onClick={() => round.set(round.value + 1)} data-testid="replay-enter" />
    </view>
  );
}

function DialogDemo() {
  const open = useLocal(false);
  return (
    <view className="flex-row">
      <Button label={t('content.motion.openDialog')} width="content" onClick={() => open.set(true)} data-testid="open-dialog" />
      <Dialog
        isOpen={open.value}
        onOpenChange={next => open.set(next)}
        label={t('content.motion.turnOnBackups')}
        description={t('content.motion.backupsDescription')}
        size="sm"
        data-testid="motion-dialog"
        actions={
          <>
            <Button label={t('content.motion.notNow')} onClick={() => open.set(false)} />
            <Button label={t('content.motion.turnOn')} variant="primary" onClick={() => open.set(false)} />
          </>
        }
      />
    </view>
  );
}

function MenuMotion() {
  return (
    <Said>
      {say => (
        <view className="flex-row">
          <Menu label={t('content.motion.openMenu')} items={[t('content.motion.rename'), t('content.motion.duplicate'), t('content.motion.moveToFolder')]
            .map(item => ({ label: item, onClick: () => say(t('content.motion.chose', { item })) }))}>
            <Button label={t('content.motion.openMenu')} endIcon="chevron-down" data-testid="open-menu" />
          </Menu>
        </view>
      )}
    </Said>
  );
}

export function Content() {
  return (
    <>
      <text className="text-body text-muted">{t('content.motion.lead')}</text>
      <text className="text-body text-muted">{t('content.motion.timing')}</text>
      <PageSection title={t('content.motion.press')}>
        <Stage caption={t('content.motion.pressCaption')}>
          <Press />
        </Stage>
      </PageSection>
      <PageSection title={t('content.motion.enter')}>
        <Stage caption={t('content.motion.enterCaption')}>
          <Enter />
        </Stage>
      </PageSection>
      <PageSection title={t('content.motion.dialog')}>
        <Stage caption={t('content.motion.dialogCaption')}>
          <DialogDemo />
        </Stage>
      </PageSection>
      <PageSection title={t('content.motion.menu')}>
        <Stage caption={t('content.motion.menuCaption')}>
          <MenuMotion />
        </Stage>
      </PageSection>
      <PageSection title={t('content.motion.waiting')}>
        <Stage caption={t('content.motion.waitingCaption')}>
          <Progress label={t('content.motion.preparingExport')} />
        </Stage>
      </PageSection>
    </>
  );
}
