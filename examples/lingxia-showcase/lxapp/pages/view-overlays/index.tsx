import '../../theme/index.css';
import { GroupPage } from '../../components/view-lab/demo';
import { overlayDemos } from '../../components/view-lab/overlays';
import type { View } from './$types';

export function render(view: View) {
  return <GroupPage id="overlays" view={view} bodies={overlayDemos} />;
}
