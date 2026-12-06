import { lx } from '@lingxia/logic';
export async function openFeedback() {
  await lx.nav.open({ page: 'feedback' }, {
    placement: 'float',
    position: 'bottom',
    size: { width: '100%', height: '80%' },
    interaction: { closeButton: true, dismiss: 'manual', modal: true },
  }).opened;
}
