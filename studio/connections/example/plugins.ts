import { Refused, type Services } from '@lotaki/studio';
import type { EnginePlugin } from '@lotaki/studio/plugins/plugins/share';
import { OPERATOR } from '@lotaki/studio/plugins/settings/share';
import type { Host } from './index';

/* The plugins of the example's server. What each one declares is what the design says about it. */

type Common = Pick<EnginePlugin, 'from' | 'version' | 'data' | 'needs' | 'health' | 'note' | 'grants' | 'settings'>;
const box: Common = { from: 'box', version: '0.1.0', data: 1, needs: [], health: 'fine', note: 'Fine', grants: [], settings: [] };
const added: Common = { ...box, from: 'added' };
const STEPS = ['Tell', 'Ask', 'Hold back', 'Stop'];

const FIRST: EnginePlugin[] = [
  {
    ...box,
    id: 'search',
    crate: 'lotaki-search',
    about: 'Finds words in text',
    does: 'Keeps an index of the words in every column that asks for one. It changes in the same transaction as the row, so a search is never behind.',
    parts: [
      { at: 'A kind of index', what: 'You name it on a column in your schema', names: ['search'] },
      { at: 'A step in a query', what: 'Only gives rows the person asking may see' },
    ],
    log: [{ when: '3 days ago', what: 'Checked its index against the rows. They match.' }],
  },
  {
    ...box,
    id: 'vector',
    crate: 'lotaki-vector',
    about: "Finds what's nearest in meaning",
    does: 'Keeps an index of embeddings. It works from the log, and looks through the newest changes itself, so results are complete.',
    parts: [
      { at: 'A kind of index', what: 'It reads the change log', names: ['vector'] },
      { at: 'A step in a query', what: "Goes on until it has enough rows you may see, or its budget runs out" },
    ],
    log: [{ when: '3 days ago', what: 'Checked its index against the rows. They match.' }],
  },
  {
    ...box,
    id: 'embed',
    crate: 'lotaki-embed',
    about: 'Keeps embeddings up to date',
    does: 'Sends changed text to a model in the background, and saves what comes back next to the row.',
    needs: ['models', 'vector'],
    health: 'behind',
    note: '4 changes behind',
    parts: [
      { at: 'In the background', what: 'Reads the change log, and remembers how far it is' },
      { at: 'Outside', what: 'Text from the columns you picked goes to a model' },
    ],
    log: [
      { when: '2 minutes ago', what: 'Waited, because the provider asked it to slow down.' },
      { when: 'Today', what: 'Made embeddings for 212 changed rows.' },
    ],
  },
  {
    ...box,
    id: 'models',
    crate: 'lotaki-models',
    about: 'Calls the models you set up',
    does: 'The other plugins ask it for text or embeddings. It knows the providers, and hides the columns a provider may not see.',
    parts: [
      { at: 'For other plugins', what: 'Text and embeddings from a model' },
      { at: 'Secrets', what: 'The key of each provider, which it can use and never store' },
      { at: 'Outside', what: 'Whatever a provider may see goes to that provider' },
    ],
    log: [{ when: 'Today', what: 'Answered 1,204 calls. 3 were tried a second time.' }],
  },
  {
    ...box,
    id: 'agents',
    crate: 'lotaki-agents',
    about: 'Runs agents next to your data',
    does: 'Runs the agents in your schema and the ones made in Studio. Without it, your database has no agent code in it at all.',
    needs: ['models'],
    parts: [
      { at: 'Its own tables', what: 'What each run did and what it remembers. They stay when you undo a run' },
      { at: 'In your schema', what: 'The blocks that describe an agent', names: ['agent'] },
      { at: 'Acting for someone', what: 'A right for one run, never more than that person has', strong: true },
    ],
    log: [{ when: 'Today', what: 'Finished 41 runs. 3 are waiting for somebody.' }],
  },
  {
    ...added,
    id: 'auth',
    crate: 'lotaki-auth',
    about: 'Accounts, passkeys and sessions',
    does: "Knows who somebody is and how surely. What they may do is up to the roles on People, and it can't change those.",
    parts: [
      { at: 'Signing in', what: 'Says which account it is, how surely, and until when' },
      { at: 'Its own tables', what: 'Accounts and sealed addresses' },
      { at: 'Web addresses', what: 'All of them start with its name', names: ['/auth'] },
    ],
    grants: [{ name: 'Tables for the whole server', about: 'One person can have an account in several tenants.' }],
    settings: [
      { id: 'factor', name: 'Second factor', about: 'Who needs one to sign in.', options: ['Nobody', 'Administrators', 'Everybody'], value: 1 },
    ],
    log: [
      { when: 'Today', what: 'Signed in 38 people.' },
      { when: 'Yesterday', what: 'Refused 12 attempts on one account, which works again by itself.', bad: true },
    ],
  },
  {
    ...added,
    id: 'watch',
    crate: 'lotaki-watch',
    about: 'Notices unusual behaviour',
    does: "Keeps a small picture of what each person usually opens, and notices when tonight looks different. It counts, and holds no values. In many countries you have to tell people about this, so check what applies to you.",
    health: 'watching',
    note: 'Only watching',
    parts: [
      { at: 'In the background', what: 'Follows the access log, and compares' },
      { at: 'Its own tables', what: "A picture of each person, sealed with that person's key" },
      { at: 'Limits', what: 'Can take a part of somebody\'s access away for a while. It never gives any', strong: true },
    ],
    grants: [{ name: 'Following the access log', about: 'It sees who opened what, a second later.' }],
    settings: [
      { id: 'most', name: 'How far it may go', about: 'For the first 30 days it only shows what it would have done.', options: STEPS, value: 0 },
      { id: 'keep', name: 'Keep each picture for', about: 'It goes at once when somebody is erased.', options: ['30 days', '90 days', 'A year'], value: 1 },
    ],
    log: [
      { when: 'Yesterday', what: 'Would have asked one person for a second factor, after 400 customers in an hour.' },
      { when: '12 days ago', what: 'Started. It has 18 days to go before it can do anything.' },
    ],
  },
  {
    ...added,
    id: 'audit',
    version: '1.0.0',
    crate: 'audit',
    about: 'Writes down who changed what',
    does: 'Adds a line for every change, in the same transaction. If the change fails, so does the line.',
    health: 'stopped',
    note: 'Stopped at a change',
    parts: [
      { at: 'Its own tables', what: 'Nobody else writes to it', names: ['audit.entry'] },
      { at: 'Before every save', what: 'Looks at changes in any table, and writes only its own' },
      { at: 'Reads more than you may', what: 'In that check only. An error from it never says what was hidden', strong: true },
      { at: 'In the background', what: 'Sends a copy to your archive' },
      { at: 'An action', what: 'For whoever has the permission with that name', names: ['audit.export'] },
    ],
    log: [
      { when: '20 minutes ago', what: 'The archive said no 5 times, so it stopped there. Every change after it waits in order.', bad: true },
      { when: 'Today', what: 'Wrote 1,930 lines.' },
    ],
  },
  {
    ...added,
    id: 'geo',
    version: '0.3.1',
    data: 2,
    crate: 'geo',
    about: 'Places on a map',
    does: 'Adds places and areas, and an index for what is near or inside one.',
    health: 'missing',
    note: 'Not in this build',
    parts: [
      { at: 'A kind of column', what: 'Kept as bytes, and still readable without the plugin', names: ['place', 'area'] },
      { at: 'A kind of index', what: 'For what is near, or inside an area', names: ['geometry'] },
    ],
    log: [{ when: '9 days ago', what: 'The server was built without it.', bad: true }],
  },
];

export const enginePlugins = (first = FIRST) => {
  let now = first;
  const change = (id: string, to: (plugin: EnginePlugin) => EnginePlugin) => {
    if (!now.some((p) => p.id === id)) throw new Refused(`There's no plugin called ${id} on this server.`);
    now = now.map((p) => (p.id === id ? to(p) : p));
  };
  return ({ need, changed }: Pick<Host, 'need' | 'changed'>): Services['plugins'] => ({
    async list() {
      need(OPERATOR);
      return now;
    },
    async set(plugin, setting, value) {
      need(OPERATOR);
      change(plugin, (p) => {
        const one = p.settings.find((s) => s.id === setting);
        if (!one?.options[value]) throw new Refused(`${plugin} has no such setting.`);
        return { ...p, settings: p.settings.map((s) => (s === one ? { ...s, value } : s)) };
      });
      changed();
    },
    async retry(plugin) {
      need(OPERATOR);
      change(plugin, (p) => {
        if (p.health !== 'stopped') throw new Refused(`${plugin} hasn't stopped, so there's nothing to try again.`);
        const log = [{ when: 'Just now', what: 'Tried again, and it worked. It carried on in order.' }, ...p.log];
        return { ...p, health: 'fine', note: 'Fine', log };
      });
      changed();
    },
  });
};
