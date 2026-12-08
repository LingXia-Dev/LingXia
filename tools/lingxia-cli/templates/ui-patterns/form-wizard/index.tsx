import { t, useAction, useLocal } from '@lingxia/view';
import { Banner } from '@liulidesign/core/Banner';
import { Button } from '@liulidesign/core/Button';
import { Checkbox } from '@liulidesign/core/Checkbox';
import { EmptyState } from '@liulidesign/core/EmptyState';
import { FormLayout } from '@liulidesign/core/FormLayout';
import { MetadataList } from '@liulidesign/core/MetadataList';
import { RadioGroup } from '@liulidesign/core/RadioGroup';
import { Stepper } from '@liulidesign/core/Stepper';
import { TextInput } from '@liulidesign/core/TextInput';
import type { View } from './$types';

type Plan = 'starter' | 'team' | 'business';

const column = 'w-full gap-6 p-4 md:max-w-[560px] md:self-center';

export function render({ data, actions }: View) {
  const step = useLocal(0);
  const company = useLocal('');
  const email = useLocal('');
  const plan = useLocal<string | null>('team');
  const seats = useLocal('5');
  const terms = useLocal(false);
  // A step's errors show once the person has tried to leave it.
  const tried = useLocal<readonly number[]>([]);
  const submit = useAction(actions.submit);

  const planLabel = (value: string | null) => value === 'starter'
    ? t('__KEY__.planStarter')
    : value === 'business' ? t('__KEY__.planBusiness') : t('__KEY__.planTeam');
  const errors = [
    {
      company: company.value.trim() === '' ? t('__KEY__.companyMissing') : undefined,
      email: /^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(email.value.trim()) ? undefined : t('__KEY__.emailInvalid'),
    },
    {
      seats: Number.isInteger(Number(seats.value)) && Number(seats.value) >= 1 ? undefined : t('__KEY__.seatsInvalid'),
    },
    {
      terms: terms.value ? undefined : t('__KEY__.termsMissing'),
    },
  ];
  const isValid = (index: number) => Object.values(errors[index]).every(error => error === undefined);
  const status = (index: number, message: string | undefined) =>
    tried.value.includes(index) && message !== undefined ? { type: 'error' as const, message } : undefined;
  const steps = [
    { id: 'company', label: t('__KEY__.stepCompany'), isInvalid: tried.value.includes(0) && !isValid(0) },
    { id: 'plan', label: t('__KEY__.stepPlan'), isInvalid: tried.value.includes(1) && !isValid(1) },
    { id: 'review', label: t('__KEY__.stepReview') },
  ];
  const last = steps.length - 1;

  async function next() {
    if (!tried.value.includes(step.value)) tried.set([...tried.value, step.value]);
    if (!isValid(step.value)) return;
    if (step.value < last) {
      step.set(step.value + 1);
      return;
    }
    await submit.run({ company: company.value, email: email.value, plan: (plan.value ?? 'team') as Plan, seats: Number(seats.value), terms: terms.value });
  }

  if (data.submitted) {
    return (
      <page title={t('__KEY__.title')}>
        <view className={column}>
          <EmptyState
            title={t('__KEY__.done')}
            description={t('__KEY__.doneHelp', { reference: data.submitted.reference })}
            actions={<Button label={t('__KEY__.again')} onClick={() => { step.set(0); tried.set([]); actions.restart(); }} data-testid="__PAGE__-again" />}
            data-testid="__PAGE__-done"
          />
        </view>
      </page>
    );
  }

  return (
    <page title={t('__KEY__.title')}>
      <scroll className="grow">
        <view className={column}>
          <text role="heading" aria-level={1} className="text-title font-semibold tracking-tight text-text">{t('__KEY__.title')}</text>
          <Stepper label={t('__KEY__.steps')} orientation="horizontal" steps={steps} value={step.value} onChange={index => { if (index < step.value) step.set(index); }} data-testid="__PAGE__-steps" />

          {step.value === 0 ? (
            <FormLayout>
              <TextInput bind={company} label={t('__KEY__.company')} isRequired status={status(0, errors[0].company)} data-testid="__PAGE__-company" />
              <TextInput bind={email} label={t('__KEY__.email')} type="email" autoComplete="email" autoCapitalize="none" isRequired status={status(0, errors[0].email)} data-testid="__PAGE__-email" />
            </FormLayout>
          ) : step.value === 1 ? (
            <FormLayout>
              <RadioGroup
                label={t('__KEY__.plan')}
                bind={plan}
                variant="card"
                items={[
                  { value: 'starter', label: t('__KEY__.planStarter'), description: t('__KEY__.planStarterHelp') },
                  { value: 'team', label: t('__KEY__.planTeam'), description: t('__KEY__.planTeamHelp') },
                  { value: 'business', label: t('__KEY__.planBusiness'), description: t('__KEY__.planBusinessHelp') },
                ]}
                data-testid="__PAGE__-plan"
              />
              <TextInput bind={seats} label={t('__KEY__.seats')} type="number" inputMode="numeric" isRequired status={status(1, errors[1].seats)} data-testid="__PAGE__-seats" />
            </FormLayout>
          ) : (
            <view className="gap-4">
              <MetadataList
                label={t('__KEY__.stepReview')}
                items={[
                  { id: 'company', label: t('__KEY__.company'), value: company.value.trim() },
                  { id: 'email', label: t('__KEY__.email'), value: email.value.trim() },
                  { id: 'plan', label: t('__KEY__.plan'), value: planLabel(plan.value) },
                  { id: 'seats', label: t('__KEY__.seats'), value: seats.value },
                ]}
                data-testid="__PAGE__-review"
              />
              <Checkbox bind={terms} label={t('__KEY__.terms')} isRequired status={status(2, errors[2].terms)} data-testid="__PAGE__-terms" />
            </view>
          )}

          {submit.status === 'failed' ? (
            <Banner error={submit.error} fallback={t('__KEY__.failed')} data-testid="__PAGE__-failed" />
          ) : null}
          <view className="flex-row justify-between gap-3">
            {step.value > 0 ? <Button label={t('__KEY__.back')} onClick={() => step.set(step.value - 1)} data-testid="__PAGE__-back" /> : <view />}
            <Button
              label={step.value === last ? t('__KEY__.submit') : t('__KEY__.continue')}
              variant="primary"
              clickAction={next}
              data-testid="__PAGE__-next"
            />
          </view>
        </view>
      </scroll>
    </page>
  );
}
