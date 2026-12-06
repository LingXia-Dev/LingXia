import '../../theme/index.css';
import { Index, LabPage, useSay } from '../../components/view-lab/demo';
import { Group } from '../../components/view-lab/groups';
import { SpecVideo } from '../../components/view-lab/spec-video';
import { groups, type GroupId } from '../../components/view-lab/text';
import type { View } from './$types';

// The index of the catalogue. Opened with `group`, it shows that group in place, under the tab
// bar; `spec=video` is the one fixture a spec needs under the tab bar.
export function render(view: View) {
  const { data } = view;
  const t = useSay();
  if (data.spec === 'video') return <LabPage title={t('title.view')} testId="view-spec-video"><SpecVideo packaged={data.packagedMedia} /></LabPage>;
  const chosen = groups.find(group => group.id === data.group)?.id as GroupId | undefined;
  return chosen ? <Group id={chosen} view={view} /> : <Index />;
}
