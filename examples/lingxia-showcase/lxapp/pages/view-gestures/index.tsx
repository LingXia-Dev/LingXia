import '../../theme/index.css';
import { GroupPage } from '../../components/view-lab/demo';
import { gestureDemos } from '../../components/view-lab/gestures';
import type { View } from './$types';

export function render(view: View) {
  return <GroupPage id="gestures" view={view} bodies={gestureDemos} />;
}
