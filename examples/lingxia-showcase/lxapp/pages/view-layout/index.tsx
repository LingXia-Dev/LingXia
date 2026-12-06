import '../../theme/index.css';
import { GroupPage } from '../../components/view-lab/demo';
import { layoutDemos, pinnedRoom } from '../../components/view-lab/layout';
import type { View } from './$types';

export function render(view: View) {
  return <GroupPage id="layout" view={view} bodies={layoutDemos} endRoom={pinnedRoom} />;
}
