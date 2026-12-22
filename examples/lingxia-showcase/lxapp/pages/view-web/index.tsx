import { GroupPage, Index } from '../../components/view-lab/demo';
import { webDemos } from '../../components/view-lab/web';
import type { View } from './$types';

export function render(view: View) {
  if (!view.data.webview) return <Index webview={false} />;
  return <GroupPage id="web" view={view} bodies={webDemos} />;
}
