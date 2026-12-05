import { errorText, t, useAction, useLocal } from '@lingxia/view';
import '../../theme/index.css';
import { Button, ErrorState, Field, Header, Page, Segmented } from '../../shared/ui';
import type { View } from './$types';

export function render({ actions }: View) {
  const categories = (['product', 'bug', 'idea'] as const).map(value => ({ value, label: t(`feedback.category.${value}`) }));
  const category = useLocal('product');
  const message = useLocal('');
  const email = useLocal('');
  const send = useAction(actions.submitFeedback);
  const canSubmit = Boolean(message.value.trim()) && !send.pending;
  const submit = () => {
    if (!canSubmit) return;
    send.run({
      category: categories.find(item => item.value === category.value)?.label ?? category.value,
      message: message.value.trim(),
      email: email.value.trim(),
    });
  };
  return (
    <Page title={t('title.feedback')}>
      <Header title={t('feedback.title')} subtitle={t('feedback.subtitle')} />
      <view className="gap-2">
        <text className="text-sm font-medium">{t('feedback.about')}</text>
        <Segmented
          testId="feedback"
          value={category.value}
          options={categories}
          disabled={send.pending}
          onChange={category.set}
        />
      </view>
      <view className="gap-1.5">
        <text className="text-sm font-medium">{t('feedback.message')}</text>
        <textarea
          data-testid="feedback-message"
          aria-label={t('feedback.message')}
          bind={message}
          disabled={send.pending}
          placeholder={t('feedback.messagePlaceholder')}
          className="h-44 px-4 py-3 rounded-2xl border border-line-strong bg-surface text-sm leading-6"
        />
      </view>
      <Field
        testId="feedback-email"
        label={t('feedback.email')}
        bind={email}
        disabled={send.pending}
        type="email"
        placeholder="you@example.com"
      />
      <Button testId="feedback-submit" disabled={!canSubmit} onClick={submit}>
        {send.pending ? t('feedback.sending') : t('feedback.send')}
      </Button>
      <ErrorState testId="feedback-error" error={send.error} />
      <text className="text-center text-xs text-muted">{t('feedback.demoOnly')}</text>
    </Page>
  );
}
