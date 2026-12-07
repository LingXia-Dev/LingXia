import { definePage, LxError } from '@lingxia/logic';

export type Status = 'submitted' | 'review' | 'approved';

export interface Request {
  id: string;
  from: string;
  subject: string;
  /** Received, in ms since the epoch. */
  received: number;
  amount: number;
  status: Status;
  body: string;
}

// Sample records; load yours in onLoad.
const requests: Request[] = [
  { id: 'r-218', from: 'Ana Lima', subject: 'Two more seats for the research tool', received: Date.UTC(2026, 10, 30, 9, 42), amount: 16, status: 'submitted', body: 'Two researchers start on the 1st and the plan has no seats left.' },
  { id: 'r-217', from: 'Kai Chen', subject: 'Conference travel, Lisbon', received: Date.UTC(2026, 10, 29, 16, 5), amount: 1180, status: 'review', body: 'Three days at the systems conference in March; flights and hotel.' },
  { id: 'r-214', from: 'Mira Patel', subject: 'Replace the shared headset', received: Date.UTC(2026, 10, 27, 11, 20), amount: 89, status: 'approved', body: 'The headset at the support desk drops calls.' },
  { id: 'r-209', from: 'Sam Ortiz', subject: 'Customer dinner', received: Date.UTC(2026, 10, 24, 18, 0), amount: 420, status: 'submitted', body: 'Dinner for six after the renewal call.' },
];

export default definePage({
  data: { requests },
  actions: page => ({
    async decide({ id, status }: { id: string; status: Status }) {
      if (!page.data.requests.some(request => request.id === id)) {
        throw new LxError(`no request ${id}`, { code: 'E_NOT_FOUND' });
      }
      page.update(d => {
        const request = d.requests.find(each => each.id === id);
        if (request) request.status = status;
      });
    },
  }),
});
