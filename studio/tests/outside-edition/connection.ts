import { Refused, type Connection, type Services, type Session } from '@lotaki/studio';
import { fails } from './fails';

const wait = (ms: number) => new Promise((done) => setTimeout(done, ms));
const TENANTS: Session['tenants'] = [
  { name: 'Acme', rights: ['secret'], about: 'Two branches' },
  { name: 'Globex', rights: [] },
  // an address has to survive any name
  { name: 'a@b/c', rights: ['secret'] },
];
const BRANCHES: Record<string, string[]> = { Acme: ['new-pricing', 'odd@name/x'] };

const listeners = new Set<() => void>();
const changed = () => listeners.forEach((l) => l());
let signedOut = false;
let tries = 0;
let waiting = 3;

/** A server of its own, so nothing in here depends on the example data. */
export default {
  about: 'Everything in here is made up for the tests.',
  async session(): Promise<Session> {
    if (fails('session') && !tries++) throw new Refused('Sign in first.');
    if (fails('tenants')) return { tenants: [] };
    if (signedOut) {
      signedOut = false;
      throw new Refused('You were signed out.');
    }
    return { tenants: TENANTS };
  },
  open(service, tenant, branch) {
    if (branch && !BRANCHES[tenant]?.includes(branch))
      throw new Refused(`${tenant} has no branch called ${branch}.`);
    const where = branch ? `${tenant} in ${branch}` : tenant;
    const makers: Partial<Services> = {
      slow: {
        async answer() {
          await wait(where === 'Acme' ? 700 : 50);
          return `Hello from ${where}`;
        },
        async about(word) {
          if (word === 'late') await wait(700);
          return `About ${word}`;
        },
        async fail() {
          signedOut = true;
          changed();
        },
        branches: async () => BRANCHES[tenant] ?? [],
        waiting: async () => waiting,
        async decide() {
          waiting--;
          changed();
        },
      },
    };
    if (!makers[service]) throw new Error(`The server has nothing for "${service}".`);
    return makers[service]!;
  },
  onChange(run) {
    listeners.add(run);
    return () => void listeners.delete(run);
  },
} satisfies Connection as Connection;
