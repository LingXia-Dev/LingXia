import { useLocal } from '@lingxia/view';
import { Held, unused } from '../example';
import { Tabs, type TabsProps } from './Tabs';

const sections = [
  { value: 'overview', label: 'Overview' },
  { value: 'activity', label: 'Activity' },
  { value: 'members', label: 'Members' },
];

const summaries: Record<string, string> = {
  overview: 'Three notebooks, 128 notes, last edited this morning.',
  activity: 'Ana edited "Q3 plan" and two others today.',
  members: 'Ana Lima, Kai Chen and Mira Patel can edit.',
};

/** Sections of one page: the underline slides to the chosen tab. */
export function Sections() {
  const section = useLocal('overview');
  return (
    <Tabs label="Project" items={sections} bind={section} data-testid="project">
      <text className="text-body text-muted">{summaries[section.value]}</text>
    </Tabs>
  );
}

const settings = [
  { value: 'general', label: 'General' }, { value: 'notifications', label: 'Notifications' }, { value: 'privacy', label: 'Privacy and security' },
  { value: 'billing', label: 'Billing' }, { value: 'integrations', label: 'Integrations' }, { value: 'advanced', label: 'Advanced' },
];

const boxes = [
  { value: 'inbox', label: 'Inbox', icon: 'mail', badge: '3' },
  { value: 'starred', label: 'Starred', icon: 'star', selectedIcon: 'star-filled' },
  { value: 'sent', label: 'Sent', icon: 'send' },
] as const;

const layouts = [
  { value: 'list', label: 'List', icon: 'list', isLabelHidden: true },
  { value: 'grid', label: 'Grid', icon: 'grid', isLabelHidden: true },
] as const;

/** Tabs that lead with an icon, one with a count read as part of its name; and icon-only tabs, still named by their labels. */
export function Icons() {
  const box = useLocal('inbox');
  const layout = useLocal('list');
  return (
    <view className="gap-6">
      <Tabs label="Mail" items={boxes} bind={box} data-testid="mail" />
      <Tabs label="Layout" items={layouts} bind={layout} className="self-start" data-testid="layout" />
    </view>
  );
}

/** More tabs than a phone has room for: each is as wide as its label and the row scrolls. */
export function Fitted() {
  const tab = useLocal('general');
  return (
    <Tabs label="Settings" items={settings} bind={tab} tabWidth="content" data-testid="settings">
      <text className="text-body text-muted">{settings.find(item => item.value === tab.value)?.label}</text>
    </Tabs>
  );
}

const ranges = [
  { value: 'day', label: 'Day' },
  { value: 'week', label: 'Week' },
  { value: 'month', label: 'Month' },
];

export function StateUnderline() {
  return <Held value="notes">{(tab, set) => <Tabs label="Sections" items={[{ value: 'notes', label: 'Notes' }, { value: 'files', label: 'Files' }]} value={tab} onChange={set} />}</Held>;
}

export function StateDisabled() {
  return (
    <Held value="notes">
      {(tab, set) => (
        <Tabs
          label="Sections"
          items={[{ value: 'notes', label: 'Notes' }, { value: 'billing', label: 'Billing', isDisabled: true }]}
          value={tab}
          onChange={set}
        />
      )}
    </Held>
  );
}

/** The home tile. */
export function Specimen() {
  return <Tabs label="Range" items={ranges.slice(0, 2)} value="week" onChange={unused} className="w-full" />;
}

/** The playground's props that are not plain values. */
export function playground() {
  return { items: sections, children: <text className="text-body text-muted">{summaries.overview}</text> } satisfies Partial<TabsProps>;
}
