import { errorText, t, useAction, useLocal } from '@lingxia/view';
import { Banner } from '@liulidesign/core/Banner';
import { Button } from '@liulidesign/core/Button';
import { SegmentedControl } from '@liulidesign/core/SegmentedControl';
import { TextArea } from '@liulidesign/core/TextArea';
import { TextInput } from '@liulidesign/core/TextInput';
import '../../theme/index.css';
import type { View } from './$types';

export function render({ actions }: View) {
  const category = useLocal('product');
  const message = useLocal('');
  const email = useLocal('');
  const send = useAction(actions.submitFeedback);
  const categories = (['product', 'bug', 'idea'] as const).map(value => ({ value, label: t(`feedback.category.${value}`), isDisabled: send.pending }));
  const canSubmit = Boolean(message.value.trim()) && !send.pending;
  const failure = send.error && errorText(send.error);
  const submit = () => {
    if (!canSubmit) return;
    send.run({
      category: categories.find(item => item.value === category.value)?.label ?? category.value,
      message: message.value.trim(),
      email: email.value.trim(),
    });
  };
  return (
    <page title={t('title.feedback')} className="bg-canvas text-text">
      <scroll data-testid="page-scroll" className="grow basis-0">
        <view className="w-full max-w-3xl self-center px-4 pt-5 pb-10 gap-4">
          <view className="items-center gap-2 pb-1">
            <text role="heading" headingLevel={1} className="text-2xl font-light text-center">{t('feedback.title')}</text>
            <text className="text-sm text-muted text-center line-clamp-3">{t('feedback.subtitle')}</text>
          </view>
          <SegmentedControl data-testid="feedback" label={t('feedback.about')} items={categories} bind={category} />
          <TextArea
            data-testid="feedback-message"
            label={t('feedback.message')}
            bind={message}
            isDisabled={send.pending}
            placeholder={t('feedback.messagePlaceholder')}
            rows={6}
          />
          <TextInput
            data-testid="feedback-email"
            label={t('feedback.email')}
            bind={email}
            isDisabled={send.pending}
            type="email"
            placeholder="you@example.com"
          />
          <Button variant="primary" data-testid="feedback-submit" label={send.pending ? t('feedback.sending') : t('feedback.send')} isDisabled={!canSubmit} onClick={submit} />
          {failure ? <Banner tone="danger" data-testid="feedback-error" title={failure} /> : null}
          <text className="text-center text-xs text-muted">{t('feedback.demoOnly')}</text>
        </view>
      </scroll>
    </page>
  );
}
