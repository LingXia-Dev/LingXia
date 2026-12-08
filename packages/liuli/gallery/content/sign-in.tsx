import { t, useLocal, useView, type MessageKey, type View } from '@lingxia/view';
import { Badge } from '@liulidesign/core/Badge';
import { Button } from '@liulidesign/core/Button';
import { Card } from '@liulidesign/core/Card';
import { Checkbox } from '@liulidesign/core/Checkbox';
import { FormLayout } from '@liulidesign/core/FormLayout';
import { Link } from '@liulidesign/core/Link';
import { TextInput } from '@liulidesign/core/TextInput';

type Actions = { signIn(): Promise<void> };

// Errors show only after the first attempt, then follow the typing until they are fixed.
function emailError(email: string) {
  if (email.trim() === '') return t('content.signIn.enterEmail');
  if (!/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(email.trim())) return t('content.signIn.emailLike', { example: 'ana@example.com' });
  return undefined;
}

function passwordError(password: string) {
  if (password === '') return t('content.signIn.enterPassword');
  if (password.length < 8) return t('content.signIn.passwordTooShort');
  return undefined;
}

// The form keeps a phone's column on wider windows rather than stretching to the page.
const column = 'w-full gap-8 md:max-w-[400px] md:self-center';

export function Content() {
  const { actions } = useView() as View<Actions>;
  const email = useLocal('');
  const password = useLocal('');
  const remember = useLocal(true);
  const tried = useLocal(false);
  const signedIn = useLocal(false);
  const last = useLocal<MessageKey | ''>('');

  const errors = { email: emailError(email.value), password: passwordError(password.value) };
  const status = (message: string | undefined) => (tried.value && message !== undefined ? { type: 'error' as const, message } : undefined);

  async function submit() {
    tried.set(true);
    if (errors.email !== undefined || errors.password !== undefined) return;
    await actions.signIn();
    signedIn.set(true);
  }

  if (signedIn.value)
    return (
      <view className={column}>
        <Card padding="lg">
          <view className="gap-4">
            <view className="flex-row items-center justify-between gap-3">
              <text role="heading" aria-level={1} className="text-title font-semibold tracking-tight text-text">{t('content.signIn.youreIn')}</text>
              <Badge label={t('content.signIn.signedIn')} tone="success" data-testid="signed-in" />
            </view>
            <text className="text-body text-muted">{t('content.signIn.signedInAs', { email: email.value.trim() })}</text>
            <Button
              label={t('content.settings.signOut')}
              width="content"
              onClick={() => { signedIn.set(false); tried.set(false); password.set(''); }}
              data-testid="sign-out"
            />
          </view>
        </Card>
      </view>
    );

  return (
    <view className={column}>
      <view className="gap-1.5 pt-2">
        <text role="heading" aria-level={1} className="text-display font-semibold tracking-tight text-text">{t('content.signIn.welcomeBack')}</text>
        <text className="text-body text-muted">{t('content.signIn.lead')}</text>
      </view>
      <FormLayout>
        <TextInput
          bind={email}
          label={t('content.signIn.email')}
          type="email"
          autoComplete="email"
          placeholder={t('content.signIn.emailPlaceholder')}
          size="lg"
          isRequired
          hasRequiredMark={false}
          status={status(errors.email)}
          data-testid="email"
        />
        <TextInput
          bind={password}
          label={t('content.signIn.password')}
          type="password"
          size="lg"
          isRequired
          hasRequiredMark={false}
          description={t('content.signIn.passwordHelp')}
          status={status(errors.password)}
          enterKeyHint="go"
          data-testid="password"
        />
        <Checkbox
          value={remember.value}
          onChange={next => remember.set(next)}
          label={t('content.signIn.rememberMe')}
          size="lg"
          description={t('content.signIn.rememberHelp')}
          data-testid="remember"
        />
      </FormLayout>
      <view className="gap-2">
        <Button label={t('guide.signIn.title')} variant="primary" size="lg" width="fill" clickAction={submit} data-testid="submit" />
        <Button label={t('content.signIn.forgotPassword')} variant="link" width="content" className="self-center" onClick={() => last.set('content.signIn.sentResetLink')} data-testid="forgot" />
      </view>
      <text className="text-center text-footnote text-muted">
        {t('content.signIn.newToNotes')}{' '}<Link label={t('content.signIn.createAccount')} onClick={() => last.set('content.signIn.openedCreateAccount')} data-testid="create" />
      </text>
      {last.value !== '' && <text role="status" className="text-center text-footnote text-muted">{t(last.value)}</text>}
    </view>
  );
}
