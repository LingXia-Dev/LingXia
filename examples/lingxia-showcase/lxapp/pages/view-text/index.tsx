import '../../theme/index.css';
import { GroupPage } from '../../components/view-lab/demo';
import { textDemos } from '../../components/view-lab/text-input';
import type { View } from './$types';

export function render(view: View) {
  return <GroupPage id="text" view={view} bodies={textDemos} />;
}
