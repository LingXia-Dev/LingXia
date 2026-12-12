import { t } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Card } from '@liulidesign/core/Card';
import { Icon } from '@liulidesign/core/Icon';

/** Over a game's backdrop: the device has no WebGPU, so the game cannot start; the way back to the list. */
export function NeedsGpu({ game, onBack }: { game: string; onBack: () => void }) {
  return (
    <view className="justify-center items-center px-6 bg-black/30" data-testid="needs-gpu">
      <Card variant="floating" padding="lg" className="w-full max-w-80">
        <view className="items-center gap-2 text-center">
          <Icon name="devices" size="lg" className="text-muted" />
          <text role="heading" aria-level={1} className="text-title font-semibold text-text text-center">{t('gpu.title')}</text>
          <text className="text-body text-muted text-center">{t('gpu.body', { game })}</text>
        </view>
        <Button label={t('gpu.back')} variant="primary" width="fill" onClick={onBack} data-testid="needs-gpu-back" />
      </Card>
    </view>
  );
}
