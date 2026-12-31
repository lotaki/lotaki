import { Refused, type Services } from '@lotaki/studio';
import type { Host } from './index';

export type Job = Awaited<ReturnType<Services['jobs']['list']>>[number];
export const FIRST_JOBS: Job[] = [
  { id: 'send_receipt', runsOn: 'insert invoice', behind: 0, paused: false },
  { id: 'embed_tickets', runsOn: 'update ticket.body', behind: 4, paused: false },
  { id: 'sync_crm', runsOn: 'update customer', behind: 0, paused: false },
];

export const jobs = ({ world, tenant, changed }: Host): Services['jobs'] => ({
  list: async () => world.jobs,
  async setPaused(id, paused) {
    if (!world.jobs.some((j) => j.id === id))
      throw new Refused(`There's no job called ${id} in ${tenant}.`);
    world.jobs = world.jobs.map((j) => (j.id === id ? { ...j, paused } : j));
    changed();
  },
});
