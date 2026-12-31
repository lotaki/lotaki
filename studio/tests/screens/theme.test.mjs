/* Every screen in both themes: whether you can read each word on it. */
import assert from 'node:assert/strict';
import { describe } from 'node:test';
import { arrived, studios, weakWords } from '../lib.mjs';

const { look } = studios('standard', 'example');
const SCREENS = [
  'agents/#Acme', 'agents/#Acme/triage/brain', 'agents/#Acme/triage/memory', 'agents/#Acme/triage/limits',
  'agents/#Acme/triage/start', 'agents/#Acme/triage/changes', 'agents/#Acme/triage/test', 'agents/#Acme/triage/versions', 'approvals/#Acme/reply', 'runs/#Acme/r-3107', 'runs/#Acme', 'tables/#Acme', 'tables/#Acme@new-pricing/ticket/1042',
  'queries/#Acme', 'functions/#Acme', 'functions/#Acme/dt_add', 'schema/#Acme', 'schema/#Acme/ticket', 'branches/#Acme', 'jobs/#Acme', 'backups/#Acme',
  'keys/#Acme', 'settings/#Acme', 'settings/#Acme/plugins', 'settings/#Acme/access-log/access.keep', 'settings/#Acme/limits',
  'settings/#Acme/browser', 'settings/#Globex/agents', 'settings/#Acme/minimums', 'settings/#Acme/providers',
  'settings/#Acme/performance', 'settings/#Acme/about',
];

const readable = (edition, at, colorScheme, options) =>
  look(`${edition}: ${at} in ${colorScheme}`, edition, `/${at}`, async (ui) => {
    await ui.heading.first().waitFor({ state: 'attached' });
    await arrived(ui.page);
    // the example edition decides the theme, so its colours in the other one take a push
    await ui.page.evaluate((to) => (document.documentElement.dataset.theme = to), colorScheme);
    assert.deepEqual(await weakWords(ui.page), []);
  }, { colorScheme, reducedMotion: 'reduce', ...options });

describe('every word can be read', { concurrency: 6 }, () => {
  for (const colorScheme of ['light', 'dark']) {
    for (const at of SCREENS) readable('standard', at, colorScheme);
    // an accent that was picked for dark
    for (const at of ['note/#Acme', 'tables/#Acme', 'settings/#Acme/notes', 'settings/#Acme/appearance']) readable('example', at, colorScheme);
  }
});
