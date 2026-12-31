import { Refused, type Services } from '@lotaki/studio';
import type { Host } from './index';

const MOMENTS = [
  'Monday 09:00',
  'Monday 17:30',
  'Yesterday 08:15',
  'Yesterday 22:40',
  'Today 11:20',
  'Today 14:05',
];

export const backups = ({ world }: Host): Services['backups'] => {
  // without a table there's nothing to back up
  const all = world.space.base.tables.length ? MOMENTS : [];
  return {
    moments: async () => all,
    async restore(moment, what) {
      if (!all.includes(moment)) throw new Refused(`There's no backup from ${moment}.`);
      // there's no database here, so there's nothing to open
      return `A copy ${what === 'tenant' ? 'of this tenant ' : ''}as of ${moment} would open next to the live one, with its agents paused.`;
    },
  };
};
