import { definePage } from '@lingxia/logic';
import { loadTrip } from './requests';

export default definePage({
  setup: () => ({ onLoad: () => loadTrip() }),
});
