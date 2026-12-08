import { t, useAction, useLocal } from '@lingxia/view';
import { Badge } from '@liulidesign/core/Badge';
import { Banner } from '@liulidesign/core/Banner';
import { Button } from '@liulidesign/core/Button';
import { Card } from '@liulidesign/core/Card';
import { Checkbox } from '@liulidesign/core/Checkbox';
import { FormLayout } from '@liulidesign/core/FormLayout';
import { TextInput } from '@liulidesign/core/TextInput';
import type { View } from './$types';

// The form keeps a phone's column on a wide window rather than stretching across it.
const column = 'w-full gap-8 p-4 md:max-w-[400px] md:self-center';

export function render({ data, actions }: View) {
  const email = useLocal('');
  const password = useLocal('');
  const remember = useLocal(true);
  // Errors show after the first try, then follow the typing until fixed.
  const tried = useLocal(false);
  const signIn = useAction(actions.signIn);

  const emailError = email.value.trim() === ''
    ? t('__KEY__.emailMissing')
    : !/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(email.value.trim()) ? t('__KEY__.emailInvalid') : undefined;
  const passwordError = password.value === '' ? t('__KEY__.passwordMissing') : undefined;
  const status = (message: string | undefined) => (tried.value && message !== undefined ? { type: 'error' as const, message } : undefined);

  async function submit() {
    tried.set(true);
    if (emailError !== undefined || passwordError !== undefined) return;
    const result = await signIn.run({ email: email.value, password: password.value, remember: remember.value });
    if (result.ok) password.set('');
  }

  if (data.user) {
    return (
      <page title={t('__KEY__.title')}>
        <view className={column}>
          <Card padding="lg">
            <view className="gap-4">
              <view className="flex-row items-center justify-between gap-3">
                <text role="heading" aria-level={1} className="text-title font-semibold tracking-tight text-text">{t('__KEY__.welcome')}</text>
                <Badge label={t('__KEY__.signedIn')} tone="success" data-testid="__PAGE__-signed-in" />
              </view>
              <text className="text-body text-muted">{t('__KEY__.signedInAs', { email: data.user.email })}</text>
              <Button label={t('__KEY__.signOut')} width="content" onClick={() => actions.signOut()} data-testid="__PAGE__-sign-out" />
            </view>
          </Card>
        </view>
      </page>
    );
  }

  return (
    <page title={t('__KEY__.title')}>
      <scroll className="grow">
        <view className={column}>
          <view className="gap-1.5 pt-2">
            <text role="heading" aria-level={1} className="text-display font-semibold tracking-tight text-text">{t('__KEY__.heading')}</text>
            <text className="text-body text-muted">{t('__KEY__.lead')}</text>
          </view>
          {signIn.status === 'failed' ? (
            <Banner
              tone="danger"
              title={t('__KEY__.failedTitle')}
              description={signIn.error?.code === 'E_PERMISSION_DENIED' ? t('__KEY__.wrongPassword') : t('__KEY__.failed')}
              data-testid="__PAGE__-failed"
            />
          ) : null}
          <FormLayout>
            <TextInput
              bind={email}
              label={t('__KEY__.email')}
              type="email"
              autoComplete="email"
              autoCapitalize="none"
              placeholder={t('__KEY__.emailPlaceholder')}
              size="lg"
              isRequired
              hasRequiredMark={false}
              status={status(emailError)}
              enterKeyHint="next"
              data-testid="__PAGE__-email"
            />
            <TextInput
              bind={password}
              label={t('__KEY__.password')}
              type="password"
              autoComplete="current-password"
              size="lg"
              isRequired
              hasRequiredMark={false}
              status={status(passwordError)}
              enterKeyHint="go"
              onSubmit={() => { void submit(); }}
              data-testid="__PAGE__-password"
            />
            <Checkbox bind={remember} label={t('__KEY__.remember')} description={t('__KEY__.rememberHelp')} size="lg" data-testid="__PAGE__-remember" />
          </FormLayout>
          <Button label={t('__KEY__.submit')} variant="primary" size="lg" width="fill" clickAction={submit} data-testid="__PAGE__-submit" />
        </view>
      </scroll>
    </page>
  );
}
