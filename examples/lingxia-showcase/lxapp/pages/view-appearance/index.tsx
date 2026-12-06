import '../../theme/index.css';
import { GroupPage } from '../../components/view-lab/demo';
import { appearanceDemos } from '../../components/view-lab/appearance';
import type { View } from './$types';

export function render(view: View) {
  return <GroupPage id="appearance" view={view} bodies={appearanceDemos} only={view.data.only || undefined} />;
}
