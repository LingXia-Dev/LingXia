import { t, useLocal, useView, type Child, type MessageKey, type VectorPath } from '@lingxia/view';
import { Avatar } from '@liulidesign/core/Avatar';
import { Badge } from '@liulidesign/core/Badge';
import { Button } from '@liulidesign/core/Button';
import { AlertDialog } from '@liulidesign/core/Dialog';
import { IconButton } from '@liulidesign/core/IconButton';
import { Menu } from '@liulidesign/core/Menu';
import { Said } from '@liulidesign/core/internal/example';
import { Item, ItemList } from '@liulidesign/core/Item';
import { RadioGroup } from '@liulidesign/core/RadioGroup';
import { Slider } from '@liulidesign/core/Slider';
import { Switch } from '@liulidesign/core/Switch';

const laptop: VectorPath[] = [{ d: 'M5 6.5h14v9H5zM3 18.5h18', fill: 'none', stroke: 'currentColor', strokeWidth: 1.8, strokeLinecap: 'round', strokeLinejoin: 'round' }];
const phone: VectorPath[] = [{ d: 'M8 3.5h8a1 1 0 0 1 1 1v15a1 1 0 0 1-1 1H8a1 1 0 0 1-1-1v-15a1 1 0 0 1 1-1zM11 17.5h2', fill: 'none', stroke: 'currentColor', strokeWidth: 1.8, strokeLinecap: 'round', strokeLinejoin: 'round' }];

// Values stay fixed ids; their words are built while rendering, so they follow the page's language.
const plans = () => [
  { value: 'Free', label: t('content.settings.free'), description: t('content.settings.freeDescription') },
  { value: 'Pro', label: t('content.settings.proPrice'), description: t('content.settings.proDescription') },
  { value: 'Team', label: t('content.settings.teamPrice'), description: t('content.settings.teamDescription') },
];
const planName: Record<string, MessageKey> = { Free: 'content.settings.free', Pro: 'content.settings.pro', Team: 'content.settings.team' };

const appearances = () => [
  { value: 'System', label: t('content.settings.system') }, { value: 'Light', label: t('content.settings.light') }, { value: 'Dark', label: t('content.settings.dark') },
];
const digests = () => [
  { value: 'Daily', label: t('content.settings.daily') }, { value: 'Weekly', label: t('content.settings.weekly') }, { value: 'Never', label: t('content.settings.never') },
];

const initialDevices: { id: string; name: string; detail: MessageKey; icon: VectorPath[] }[] = [
  { id: 'mac', name: 'MacBook Air', detail: 'content.settings.thisDevice', icon: laptop },
  { id: 'iphone', name: 'iPhone 15', detail: 'content.settings.activeToday', icon: phone },
  { id: 'tablet', name: 'MatePad 11', detail: 'content.settings.activeDaysAgo', icon: phone },
];

/** One titled list of rows, the way a settings screen reads; the heading names the list. */
function Group({ title, footer, children }: { title: string; footer?: string; children: Child }) {
  return (
    <view className="gap-2">
      <text role="heading" aria-level={2} className="text-footnote font-medium text-muted">{title}</text>
      <ItemList label={title}>{children}</ItemList>
      {footer !== undefined && <text className="text-footnote text-muted">{footer}</text>}
    </view>
  );
}

/** A row that sets a value: the label and its help on the left, the current choice as a menu on the right. */
function ChoiceRow({ label, help, value, options, onChange, testId }: { label: string; help: string; value: string; options: { value: string; label: string }[]; onChange: (next: string) => void; testId: string }) {
  return (
    <Item
      label={label}
      description={help}
      endContent={
        <Menu
          label={label}
          size="sm"
          alignment="end"
          items={[{ type: 'radio', value, onChange, options: options.map(option => ({ ...option, 'data-testid': `${testId}-${option.value.toLowerCase()}` })) }]}
        >
          <Button label={options.find(option => option.value === value)?.label ?? value} variant="ghost" size="sm" endIcon="chevron-down" edge="end" data-testid={testId} />
        </Menu>
      }
    />
  );
}

export function Content() {
  const appearance = useLocal('System');
  const digest = useLocal('Weekly');
  const textSize = useLocal(3);
  const plan = useLocal<string | null>('Pro');
  const cellular = useLocal(false);
  const devices = useLocal(initialDevices.map(device => device.id));
  const confirming = useLocal(false);
  const scheduled = useLocal(false);
  const isWide = useView().env.sizeClass === 'regular';

  return (
    <>
      {/* Beside the sidebar the workspace already shows the page's title. */}
      {!isWide && <text role="heading" aria-level={1} className="text-title font-semibold tracking-tight text-text">{t('guide.settings.title')}</text>}
      <Group title={t('content.settings.account')}>
        <Item
          label="Ana Lima"
          description="ana@example.com"
          startContent={<Avatar name="Ana Lima" isDecorative />}
          endContent={<Badge label={t(planName[plan.value ?? 'Free'])} tone="accent" />}
          data-testid="account"
        />
      </Group>

      <view className="gap-2">
        <text role="heading" aria-level={2} className="text-footnote font-medium text-muted">{t('content.settings.plan')}</text>
        <RadioGroup bind={plan} label={t('content.settings.plan')} isLabelHidden items={plans()} variant="card" data-testid="plan" />
      </view>

      <Group title={t('content.settings.general')}>
        <ChoiceRow
          label={t('content.settings.appearance')}
          help={t('content.settings.appearanceHelp')}
          value={appearance.value}
          options={appearances()}
          onChange={next => appearance.set(next)}
          testId="appearance"
        />
        <ChoiceRow
          label={t('content.settings.emailDigest')}
          help={t('content.settings.emailDigestHelp')}
          value={digest.value}
          options={digests()}
          onChange={next => digest.set(next)}
          testId="digest"
        />
        <Slider
          bind={textSize}
          label={t('content.settings.textSize')}
          valueLabel={t('content.settings.textSizeValue', { size: ['smallest', 'small', 'default', 'large', 'largest'][textSize.value - 1] })}
          min={1}
          max={5}
          variant="row"
          data-testid="text-size"
        />
        <Item label={t('content.settings.offlineNotes')} endContent={<Badge label={t('content.settings.synced')} tone="success" size="sm" />} />
        <Switch bind={cellular} label={t('content.settings.mobileData')} variant="row" data-testid="cellular" />
      </Group>

      <Said>
        {say => (
          <Group title={t('content.settings.devices')} footer={t('content.settings.devicesFooter')}>
            {initialDevices
              .filter(device => devices.value.includes(device.id))
              .map(device => (
                <Item
                  key={device.id}
                  label={device.name}
                  description={t(device.detail)}
                  startContent={<vector aria-hidden paths={device.icon} viewBox={[0, 0, 24, 24]} className="size-5 text-muted" />}
                  endContent={
                    <Menu
                      label={t('content.settings.deviceActions', { device: device.name })}
                      size="sm"
                      alignment="end"
                      items={[
                        { label: t('content.motion.rename'), onClick: () => say(t('content.settings.choseRename', { device: device.name })) },
                        { type: 'divider' },
                        {
                          label: t('content.settings.signOut'),
                          variant: 'destructive',
                          isDisabled: device.id === 'mac',
                          onClick: () => devices.set(devices.value.filter(id => id !== device.id)),
                          'data-testid': `sign-out-${device.id}`,
                        },
                      ]}
                    >
                      <IconButton label={t('content.settings.deviceActions', { device: device.name })} icon="more" size="sm" edge="end" data-testid={`device-${device.id}`} />
                    </Menu>
                  }
                />
              ))}
          </Group>
        )}
      </Said>

      <Group title={t('content.settings.dangerZone')}>
        {scheduled.value ? (
          <Item
            label={t('content.settings.deletionScheduled')}
            description={t('content.settings.deletionScheduledDetail')}
            endContent={<Button label={t('content.settings.cancel')} size="sm" onClick={() => scheduled.set(false)} data-testid="cancel-deletion" />}
            data-testid="deletion-scheduled"
          />
        ) : (
          <Item
            label={t('content.settings.deleteAccount')}
            description={t('content.settings.deleteAccountDetail')}
            variant="destructive"
            hasChevron
            onClick={() => confirming.set(true)}
            data-testid="delete-account"
          />
        )}
      </Group>

      <AlertDialog
        isOpen={confirming.value}
        onOpenChange={next => confirming.set(next)}
        label={t('content.settings.deleteTitle')}
        description={t('content.settings.deleteDescription')}
        confirmLabel={t('content.settings.delete')}
        confirmAction={async () => scheduled.set(true)}
        cancelLabel={t('content.settings.keepAccount')}
        isDestructive
        data-testid="delete-dialog"
      />
    </>
  );
}
