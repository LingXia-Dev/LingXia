import '../../theme/index.css';
import { GroupPage } from '../../components/view-lab/demo';
import { motionDemos } from '../../components/view-lab/motion';
import type { View } from './$types';

export function render(view: View) {
  return <GroupPage id="motion" view={view} bodies={motionDemos} />;
}
