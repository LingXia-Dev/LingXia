import { definePage, LxError } from '@lingxia/logic';

export type Plan = 'starter' | 'team' | 'business';

export interface Application {
  company: string;
  email: string;
  plan: Plan;
  seats: number;
  terms: boolean;
}

const plans: Plan[] = ['starter', 'team', 'business'];

export default definePage({
  data: {
    submitted: null as { reference: string } | null,
  },
  actions: page => ({
    // Checked again here: the View's checks help the person, these protect the service.
    async submit(application: Application) {
      if (!application.company.trim() || !/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(application.email.trim())
        || !plans.includes(application.plan) || !(application.seats >= 1) || !application.terms) {
        throw new LxError('incomplete application', { code: 'E_INVALID_ARGUMENT' });
      }
      const reference = `APP-${String(Date.now()).slice(-6)}`;
      page.update(d => { d.submitted = { reference }; });
      return reference;
    },
    restart() {
      page.update(d => { d.submitted = null; });
    },
  }),
});
