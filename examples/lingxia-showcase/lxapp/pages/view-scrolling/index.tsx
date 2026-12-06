import '../../theme/index.css';
import { GroupPage } from '../../components/view-lab/demo';
import { scrollingDemos } from '../../components/view-lab/scrolling';
import type { View } from './$types';

export function render(view: View) {
  return <GroupPage id="scrolling" view={view} bodies={scrollingDemos} />;
}
