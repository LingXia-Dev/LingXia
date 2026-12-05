import { errorText, t, useConfirmLeave, useLocal } from '@lingxia/view';
import { Banner } from '@liulidesign/core/Banner';
import { Button } from '@liulidesign/core/Button';
import { Section } from '@liulidesign/core/Section';
import { TextInput } from '@liulidesign/core/TextInput';
import '../../theme/index.css';

export function render() {
  const saved = useLocal('');
  const draft = useLocal('');
  const dirty = draft.value !== saved.value;
  const guard = useConfirmLeave({ enabled: dirty });
  const failure = guard.error && errorText(guard.error);
  return (
    <page title={t('title.leaveGuard')} className="bg-canvas text-text">
      <scroll data-testid="page-scroll" className="grow basis-0">
        <view className="w-full max-w-3xl self-center px-4 pt-5 pb-10 gap-4">
          <text className="text-sm text-muted text-center line-clamp-3">{t('leave.intro')}</text>
          <Section title={t('leave.draft')}>
            <TextInput data-testid="leave-draft" label={t('leave.draft')} isLabelHidden bind={draft} placeholder={t('leave.placeholder')} />
            <view className="flex-row items-center justify-between gap-2">
              <text data-testid="leave-status" className="text-xs text-muted">
                {dirty ? t('leave.unsaved') : t('leave.saved')}
              </text>
              <text data-testid="leave-requests" className="text-xs text-muted">{t('leave.requests', { count: guard.requests })}</text>
            </view>
            <Button variant="primary" data-testid="leave-save" label={t('leave.save')} isDisabled={!dirty} onClick={() => saved.set(draft.value)} />
          </Section>
          {guard.leaving && (
            <Section data-testid="leave-confirm" title={t('leave.confirmTitle')}>
              <text data-testid="leave-question" className="text-sm">
                {t('leave.confirmBody')}
              </text>
              <view className="grid gap-2 grid-cols-2">
                <Button variant="secondary" data-testid="leave-keep" label={t('leave.keep')} onClick={() => guard.answer(false)} />
                <Button variant="destructive" data-testid="leave-discard" label={t('leave.discard')} onClick={() => guard.answer(true)} />
              </view>
            </Section>
          )}
          {failure ? <Banner tone="danger" data-testid="leave-error" title={failure} /> : null}
        </view>
      </scroll>
    </page>
  );
}
