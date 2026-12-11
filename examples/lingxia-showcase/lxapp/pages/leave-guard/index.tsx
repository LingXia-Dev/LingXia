import { t, useConfirmLeave, useLocal } from '@lingxia/view';
import { Banner } from '@liulidesign/core/Banner';
import { Button } from '@liulidesign/core/Button';
import { Section } from '@liulidesign/core/Section';
import { TextInput } from '@liulidesign/core/TextInput';

export function render() {
  const saved = useLocal('');
  const draft = useLocal('');
  const dirty = draft.value !== saved.value;
  const guard = useConfirmLeave({ enabled: dirty });
  return (
    <page title={t('title.leaveGuard')} className="bg-canvas text-text">
      <scroll data-testid="page-scroll" className="grow basis-0">
        <view className="w-full max-w-3xl self-center px-4 pt-5 pb-10 gap-4">
          <text className="text-sm text-muted text-center line-clamp-3">{t('leave.intro')}</text>
          <Section title={t('leave.draft')}>
            <TextInput data-testid="leave-draft" label={t('leave.draft')} labelHidden bind={draft} placeholder={t('leave.placeholder')} />
            <text data-testid="leave-status" className="text-xs text-muted">
              {dirty ? t('leave.unsaved') : t('leave.saved')}
            </text>
            <Button variant="primary" data-testid="leave-save" label={t('leave.save')} disabled={!dirty} onClick={() => saved.set(draft.value)} />
          </Section>
          {guard.leaving && (
            <Section data-testid="leave-confirm" title={t('leave.confirmTitle')}>
              <text data-testid="leave-question" className="text-sm">
                {t('leave.confirmBody')}
              </text>
              <view className="grid gap-2 grid-cols-2">
                <Button variant="secondary" data-testid="leave-keep" label={t('leave.keep')} onClick={guard.stay} />
                <Button variant="destructive" data-testid="leave-discard" label={t('leave.discard')} onClick={guard.leave} />
              </view>
            </Section>
          )}
          <Banner error={guard.error} data-testid="leave-error" />
        </view>
      </scroll>
    </page>
  );
}
