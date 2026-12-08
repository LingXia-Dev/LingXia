import { t, useLocal } from '@lingxia/view';
import { Avatar } from '@liulidesign/core/Avatar';
import { Button } from '@liulidesign/core/Button';
import { AlertDialog } from '@liulidesign/core/Dialog';
import { Item, ItemList } from '@liulidesign/core/Item';
import { RadioGroup } from '@liulidesign/core/RadioGroup';
import { Section } from '@liulidesign/core/Section';
import { Select } from '@liulidesign/core/Select';
import { Switch } from '@liulidesign/core/Switch';
import type { View } from './$types';

type Settings = View['data']['settings'];

export function render({ data, actions }: View) {
  const confirming = useLocal(false);
  const { settings, account } = data;
  const appearances = [
    { value: 'system', label: t('__KEY__.appearanceSystem'), description: t('__KEY__.appearanceSystemHelp') },
    { value: 'light', label: t('__KEY__.appearanceLight') },
    { value: 'dark', label: t('__KEY__.appearanceDark') },
  ];
  const digests = [
    { value: 'daily', label: t('__KEY__.digestDaily') },
    { value: 'weekly', label: t('__KEY__.digestWeekly') },
    { value: 'never', label: t('__KEY__.digestNever') },
  ];

  return (
    <page title={t('__KEY__.title')}>
      <scroll className="grow">
        <view className="w-full gap-6 p-4 md:max-w-[640px] md:self-center">
          <text role="heading" aria-level={1} className="text-title font-semibold tracking-tight text-text">{t('__KEY__.title')}</text>

          <Section title={t('__KEY__.account')}>
            {account ? (
              <ItemList label={t('__KEY__.account')}>
                <Item
                  label={account.name}
                  description={account.email}
                  startContent={<Avatar name={account.name} isDecorative />}
                  data-testid="__PAGE__-account"
                />
              </ItemList>
            ) : (
              <text className="text-body text-muted" data-testid="__PAGE__-signed-out">{t('__KEY__.signedOut')}</text>
            )}
          </Section>

          <Section title={t('__KEY__.appearance')}>
            <RadioGroup
              label={t('__KEY__.appearance')}
              isLabelHidden
              items={appearances}
              value={settings.appearance}
              onChange={value => actions.setAppearance({ appearance: value as Settings['appearance'] })}
              data-testid="__PAGE__-appearance"
            />
          </Section>

          <Section title={t('__KEY__.notifications')}>
            <ItemList label={t('__KEY__.notifications')}>
              <Switch
                label={t('__KEY__.push')}
                description={t('__KEY__.pushHelp')}
                variant="row"
                // Logic's data is the state: the switch is busy while it saves, then shows the saved value.
                value={settings.notifications}
                onChange={() => {}}
                changeAction={on => actions.setNotifications({ on })}
                data-testid="__PAGE__-push"
              />
            </ItemList>
            <Select
              label={t('__KEY__.digest')}
              description={t('__KEY__.digestHelp')}
              items={digests}
              value={settings.digest}
              onChange={value => { if (value) actions.setDigest({ digest: value as Settings['digest'] }); }}
              data-testid="__PAGE__-digest"
            />
          </Section>

          {account ? (
            <Button
              label={t('__KEY__.signOut')}
              variant="destructive"
              width="fill"
              onClick={() => confirming.set(true)}
              data-testid="__PAGE__-sign-out"
            />
          ) : null}
          <AlertDialog
            isOpen={confirming.value}
            onOpenChange={confirming.set}
            label={t('__KEY__.signOutQuestion')}
            description={t('__KEY__.signOutHelp')}
            confirmLabel={t('__KEY__.signOut')}
            confirmAction={() => actions.signOut()}
            isDestructive
            data-testid="__PAGE__-confirm"
          />
        </view>
      </scroll>
    </page>
  );
}
