/*
 * The core in a real browser: the frame, the menu, the scope and the shared pieces. It runs on an edition
 * of its own, in outside-edition/, so it doesn't depend on any plugin that comes with Studio.
 */
import assert from 'node:assert/strict';
import { describe } from 'node:test';
import { holdBack, PHONE, studios, weakWords } from './lib.mjs';

const { look: lookIn, atEveryWidth } = studios('@studio-test/outside');
const look = (name, at, steps, options) => lookIn(name, '@studio-test/outside', at, steps, options);
const ON_PURPOSE = /Crashed on purpose|The file did not load/;
const WIDE = { viewport: { width: 1440, height: 900 } };
const isFocused = (e) => e.evaluate((e) => e === document.activeElement);
/** Text that changes by itself: waits until it's this. */
const becomes = (page, id, words) =>
  page.waitForFunction(([id, words]) => document.getElementById(id)?.textContent === words, [id, words]);

describe('addresses', { concurrency: 6 }, () => {
  look('a page has its own address, and back and forward work', '/', async (ui) => {
    const { page } = ui;
    await ui.says(ui.heading, 'Slow');
    assert.equal(await page.title(), 'Slow | Outside Studio');
    await ui.button('Go inside').click();
    // it's another page for Next.js, so the address follows a moment later
    await page.waitForURL(({ pathname, hash }) => pathname + hash === '/slow/#Acme/a%2Fb/c%20d/%40');
    await ui.says(page.locator('#place'), '["","a/b","c d","@"]');
    // the same place again isn't another step back
    await ui.button('Go inside').click();
    await ui.menu.getByRole('link', { name: 'Pieces' }).click();
    await ui.says(ui.heading, 'Pieces.');
    assert.equal(await page.title(), 'Pieces | Outside Studio');
    assert.equal(await ui.focus(), 'main');
    await page.goBack();
    await ui.says(page.locator('#place'), '"a/b"');
    await page.goForward();
    await ui.says(ui.heading, 'Pieces.');
    // a click with a key held is the browser's, so it opens a tab
    const [tab] = await Promise.all([
      page.context().waitForEvent('page'),
      ui.menu.getByRole('link', { name: 'Tall' }).click({ modifiers: ['ControlOrMeta'] }),
    ]);
    await tab.waitForURL('**/tall/#Acme');
    await ui.says(ui.heading, 'Pieces.');
  });

  look('an address can change without another step back', '/slow/#Acme/first', async (ui) => {
    const { page } = ui;
    await ui.button('Go inside').click();
    await ui.button('Step on').click();
    assert.equal(await ui.at(), '/slow/#Acme/next');
    await ui.says(page.locator('#place'), '["","next"]');
    await page.goBack();
    await ui.says(page.locator('#place'), '["","first"]');
    // to another page too, which goes through Next.js
    await page.goForward();
    await ui.says(page.locator('#place'), '["","next"]');
    await ui.button('Swap the page').click();
    await ui.says(ui.heading, 'Pieces.');
    await page.goBack();
    await ui.says(page.locator('#place'), '["","first"]');
  });

  look('you can type anything after the #', '/slow/#Acme', async (ui) => {
    const { page } = ui;
    const place = page.locator('#place');
    await ui.says(page.locator('#answer'), 'Hello from Acme');
    // a % that means nothing, in every part of an address
    for (const [typed, shown, at] of [
      ['Acme/%E0%A4%A', '["","%E0%A4%A"]', 'Acme/%25E0%25A4%25A'],
      ['Acme@new-pricing/100%/a b', '["new-pricing","100%","a b"]', 'Acme@new-pricing/100%25/a%20b'],
      ['Acme@odd@name%2Fx/', '["odd@name/x",""]', 'Acme@odd%40name%2Fx/'],
    ]) {
      await page.evaluate((hash) => (location.hash = hash), typed);
      await becomes(page, 'place', shown);
      await page.waitForFunction((hash) => location.hash === `#${hash}`, at);
      // Next.js needs a moment to give up on a page
      await page.waitForTimeout(300);
      assert.equal(await place.textContent(), shown);
    }
    await page.evaluate(() => (location.hash = '50%'));
    await ui.says(page.locator('.crash'), 'for the tenant 50%');
    await page.goBack();
    await becomes(page, 'place', '["odd@name/x",""]');
    // the same when it's the first address you open, and when you come back to it
    await page.goto('about:blank');
    await page.goto('/slow/#Acme/%E0%A4%A');
    await becomes(page, 'place', '["","%E0%A4%A"]');
    await ui.menu.getByRole('link', { name: 'Pieces' }).click();
    await ui.says(ui.heading, 'Pieces.');
    await page.goBack();
    await becomes(page, 'place', '["","%E0%A4%A"]');
  });

  look('a page nobody has', '/nope/#Acme', async (ui) => {
    await ui.says(ui.heading, 'Nothing here.');
    // another tenant is still the same address
    await ui.scope('Tenant').click();
    await ui.button('Globex').click();
    await ui.says(ui.scope('Tenant'), 'Globex');
    assert.equal(await ui.at(), '/nope/#Globex');
    await ui.says(ui.heading, 'Nothing here.');
  }, { expected: /status of 404/ });

  look('a tenant and a branch can have any name', '/slow/#a%40b%2Fc/%E0%A4%A', async (ui) => {
    const { page } = ui;
    await ui.says(ui.scope('Tenant'), 'a@b/c');
    await ui.says(page.locator('#answer'), 'Hello from a@b/c');
    await ui.says(page.locator('#place'), '["","%E0%A4%A"]');
    await page.goto('/slow/#Acme@odd%40name%2Fx/here');
    await ui.says(page.locator('#answer'), 'Hello from Acme in odd@name/x');
    await ui.says(page.locator('#place'), '["odd@name/x","here"]');
    assert.match(await ui.menu.getByRole('link', { name: 'Tall' }).getAttribute('href'), /^\/tall\/#Acme@odd%40name%2Fx$/);
    // written by hand, with the @ of the name left as it is
    await page.goto('/slow/#Acme@odd@name%2Fx');
    await ui.says(page.locator('#place'), '["odd@name/x"]');
  });

  look('you are told when a page is not for you', '/secret/#Globex', async (ui) => {
    const { page } = ui;
    await ui.says(page.locator('.crash'), "You can't open this in Globex.");
    // the menu leaves it out
    assert.equal(await ui.menu.getByRole('link', { name: 'Secret' }).count(), 0);
    await page.goto('/slow/#Umbrella@x');
    await ui.says(ui.heading, 'Not yours to open.');
    await ui.says(page.locator('.crash'), 'for the tenant Umbrella');
    assert.equal(await page.locator('.brs, #bar').count(), 0);
  });

  look('someone without any tenant', '/slow/?fail=tenants', async (ui) => {
    await ui.says(ui.page.locator('.crash'), "The server doesn't list any tenant for you.");
    await ui.says(ui.scope('Tenant'), 'No tenant');
  });

  look('a server that turns you away', '/slow/?fail=session#Acme', async (ui) => {
    await ui.says(ui.heading, "Can't connect. Sign in first.");
    await ui.button('Try again').click();
    await ui.says(ui.page.locator('#answer'), 'Hello from Acme');
    // and later, while you're in the middle of something
    await ui.button('Sign out').click();
    await ui.says(ui.heading, "Can't connect. You were signed out.");
    await ui.button('Try again').click();
    await ui.says(ui.heading, 'Slow');
  });
});

describe('the scope', { concurrency: 6 }, () => {
  look('the list of tenants', '/slow/#Acme/here', async (ui) => {
    const { page } = ui;
    const list = ui.scope('Tenant');
    const open = page.locator('.scp[open]');
    await list.click();
    await ui.says(ui.button('Acme'), 'Two branches');
    await ui.button(/^Acme/).click();
    assert.equal(await ui.at(), '/slow/#Acme/here');
    assert.equal(await isFocused(list), true);
    await list.click();
    await page.keyboard.press('a');
    await page.keyboard.press('Escape');
    assert.equal(await open.count(), 0);
    // with nothing open, Escape does nothing
    await page.keyboard.press('Escape');
    await list.click();
    await ui.heading.click();
    assert.equal(await open.count(), 0);
    await list.click();
    await ui.button('Globex').click();
    await ui.says(page.locator('#answer'), 'Hello from Globex');
    assert.equal(await ui.at(), '/slow/#Globex');
  });

  look('a branch is part of the question, the address and the links', '/slow/#Acme/here', async (ui) => {
    const { page } = ui;
    await ui.says(page.locator('#answer'), 'Hello from Acme');
    await ui.scope('Branch').click();
    await ui.button('new-pricing').first().click();
    await ui.says(page.locator('#answer'), 'Hello from Acme in new-pricing');
    // you stay at the same place
    assert.equal(await ui.at(), '/slow/#Acme@new-pricing/here');
    await ui.says(page.locator('#bar'), "You're in new-pricing.");
    // the group that follows the branch says so, and the others don't
    assert.deepEqual(await page.locator('.rail nav h2').allTextContents(), ['Data, in new-pricing', 'Running it', 'Trouble']);
    await ui.menu.getByRole('link', { name: 'Tall' }).click();
    await ui.says(ui.heading, 'Tall.');
    assert.equal(await ui.at(), '/tall/#Acme@new-pricing');
    await ui.says(page.locator('#bar'), "You're in new-pricing.");
    // another tenant starts at its main branch
    await ui.scope('Tenant').click();
    await ui.button('Globex').click();
    assert.equal(await ui.at(), '/tall/#Globex');
    await page.goBack();
    await ui.button('Leave new-pricing').click();
    assert.equal(await ui.at(), '/tall/#Acme');
    assert.equal(await page.locator('#bar').count(), 0);
    assert.equal(await ui.focus(), 'main');
  });

  look('a link can go to another branch', '/slow/#Acme', async (ui) => {
    await ui.link('The same in new-pricing').click();
    assert.equal(await ui.at(), '/slow/#Acme@new-pricing/here');
    await ui.link('To the pieces').click();
    await ui.says(ui.heading, 'Pieces.');
    assert.equal(await ui.at(), '/pieces/#Acme@new-pricing');
  });

  look('a branch that is not there is refused, and never shown as the main one', '/slow/#Acme@gone', async (ui) => {
    // in the server's own words, because nothing stopped working
    await ui.says(ui.page.locator('.vw .crash'), 'Acme has no branch called gone.');
    assert.equal(await ui.page.getByText('stopped working').count(), 0);
    assert.equal(await ui.page.locator('#answer').count(), 0);
  }, { expected: /no branch called gone/ });

  look('at the top address, a branch opens the first page', '/#Acme', async (ui) => {
    await ui.scope('Branch').click();
    await ui.button('new-pricing').first().click();
    await ui.says(ui.page.locator('#place'), '["new-pricing"]');
    assert.equal(await ui.at(), '/slow/#Acme@new-pricing');
  });

  look('a scope that crashes leaves the menu standing', '/slow/?fail=scope#Acme', async (ui) => {
    const { page } = ui;
    await ui.says(ui.scope('Acme').locator('small'), /^Branch stopped working$/);
    // the tenants next to it still work
    await ui.scope('Acme').click();
    await ui.says(page.locator('.scp .bad'), 'Branch stopped working.');
    await ui.button('Globex').click();
    // another place is another try, and this time it works
    await ui.says(ui.scope('Globex').locator('small'), /main$/);
    await ui.menu.getByRole('link', { name: 'Tall' }).click();
    await ui.says(ui.heading, 'Tall.');
  }, { expected: ON_PURPOSE });

  look('an answer to what you asked before comes too late', '/slow/#Acme/late', async (ui) => {
    const { page } = ui;
    const about = page.locator('#about');
    await page.locator('#place').waitFor();
    assert.equal(await about.count(), 0);
    await ui.button('Step on').click();
    await ui.says(about, 'About next');
    await page.evaluate(() => window.letGo());
    // Acme's own answer was held back too, so by now the late one is there as well
    await ui.says(page.locator('#answer'), 'Hello from Acme');
    assert.equal(await about.count(), 1);
    assert.equal(await about.textContent(), 'About next');
  }, { first: ({ page }) => page.addInitScript(holdBack) });

  look('answers that come late, and links that lead nowhere', '/slow/#Acme', async (ui) => {
    const { page } = ui;
    const answer = page.locator('#answer');
    await ui.says(page.locator('.wait'), 'Loading');
    // Acme's answer is still on its way, and it mustn't end up in Globex
    await ui.scope('Tenant').click();
    await ui.button('Globex').click();
    await ui.says(answer, 'Hello from Globex');
    await page.evaluate(() => window.letGo());
    await page.waitForTimeout(300);
    assert.equal(await answer.textContent(), 'Hello from Globex');
    // the count beside Slow is there, and the one that failed isn't
    await ui.menu.getByRole('link', { name: 'Slow 17' }).waitFor();
    assert.equal(await ui.menu.getByRole('link', { name: 'Crash', exact: true }).count(), 1);
    await ui.says(page.locator('.emp'), 'has nothing for "nobody"');
    assert.equal(await ui.link('Keys are not in this edition').count(), 0);
    await ui.link('Stopped link').click();
    assert.equal(await ui.at(), '/slow/#Globex');
  }, { first: ({ page }) => page.addInitScript(holdBack) });
});

describe('the menu', { concurrency: 6 }, () => {
  look('what you find with Ctrl K', '/slow/#Acme', async (ui) => {
    const { page } = ui;
    const box = page.getByRole('dialog', { name: 'Go to' });
    await ui.says(ui.heading, 'Slow');
    await page.keyboard.press('k');
    assert.equal(await box.isVisible(), false);
    await page.keyboard.press('Control+k');
    await ui.field.fill('nothing like it');
    await ui.says(box, 'Nothing with those words.');
    await page.keyboard.press('Enter');
    assert.equal(await box.isVisible(), true);
    await ui.field.fill('');
    // down to the first, and up twice past the field to the last
    await page.keyboard.press('ArrowDown');
    assert.match(await ui.focus(), /^Slow/);
    await page.keyboard.press('ArrowUp');
    await page.keyboard.press('ArrowUp');
    assert.equal(await isFocused(box.locator('li button').last()), true);
    await page.keyboard.press('Escape');
    await box.waitFor({ state: 'hidden' });
    await ui.button('Go to').click();
    await page.mouse.click(5, 5);
    await box.waitFor({ state: 'hidden' });
    await ui.button('Go to').click();
    // what you typed the last time is gone
    assert.equal(await ui.field.inputValue(), '');
    await ui.field.fill('  TALL ');
    await page.keyboard.press('Enter');
    await ui.says(ui.heading, 'Tall.');
    // a command from a plugin
    await page.keyboard.press('Control+k');
    await ui.button('Go to the pieces').click();
    await ui.says(ui.heading, 'Pieces.');
  });

  look('a command that fails says so', '/slow/#Acme', async (ui) => {
    for (const [command, words] of [
      ['Throw an error', "Throw an error: That didn't work. It broke"],
      ['Throw something odd', "Throw something odd: That didn't work."],
    ]) {
      await ui.button('Go to').click();
      assert.equal(await ui.button(/Not for you/).count(), 0);
      await ui.button(command).click();
      await ui.says(ui.said, words);
    }
    await ui.button('Fail').click();
    await ui.says(ui.said, "That didn't work. No luck");
    // what was said goes away by itself
    await ui.page.waitForFunction(() => !document.querySelector('.said').textContent, null, { timeout: 8000 });
  });

  look('a plugin can be turned off and on, with the ones that need it', '/slow/#Acme', async (ui) => {
    const { page } = ui;
    await ui.button('Turn off Branches').click();
    await ui.button('Turn on Branches. You turned it off.').waitFor();
    assert.equal(await page.locator('.brs').count(), 0);
    assert.equal(await ui.menu.getByRole('link', { name: 'Pieces' }).count(), 0);
    await ui.button('Turn on Branches').click();
    await ui.menu.getByRole('link', { name: 'Pieces' }).waitFor();
    // the page you're on goes with its plugin, and can bring itself back
    await ui.button('Turn off Trouble').click();
    await ui.says(ui.heading, 'Turned off.');
    assert.equal(await page.evaluate(() => localStorage.getItem('lotaki-studio-off')), 'trouble');
    await ui.button('Turn it on').click();
    await ui.says(ui.heading, 'Slow');
  });

  look('with the usual first page off, nothing stands in when nothing is left', '/#Acme', async (ui) => {
    await ui.says(ui.heading, 'Nothing here.');
  }, { kept: { 'lotaki-studio-off': 'trouble tools' } });

  look('with only one plugin off, the rest stays', '/pieces/#Acme', async (ui) => {
    await ui.says(ui.heading, 'Turned off.');
    await ui.says(ui.page.locator('.crash'), 'This page is part of Branches. You turned it off.');
    await ui.button('Turn it on').click();
    await ui.says(ui.heading, 'Pieces.');
  }, { kept: { 'lotaki-studio-off': 'branches' } });

  // a browser can refuse to open its storage at all, or open it and have no room
  for (const [name, refuse] of [
    ['a browser that blocks storage', () =>
      Object.defineProperty(window, 'localStorage', {
        get() {
          throw new DOMException('Access is denied for this document.', 'SecurityError');
        },
      })],
    ['a browser with no room left', () => {
      Storage.prototype.setItem = () => {
        throw new DOMException('Exceeded the quota.', 'QuotaExceededError');
      };
    }],
  ])
    look(`${name} still does what you choose`, '/slow/#Acme', async (ui) => {
      const { page } = ui;
      const width = (is) =>
        page.waitForFunction((is) => document.querySelector('.rail')?.offsetWidth === is, is);
      await ui.says(ui.heading, 'Slow');
      await ui.button('Fold the menu').click();
      await width(65);
      await ui.button('Turn off Branches').click();
      await ui.button('Turn on Branches. You turned it off.').waitFor();
      await ui.button('Turn on Branches').click();
      await ui.button('Turn off Branches').waitFor();
    }, { first: ({ page }) => page.addInitScript(refuse) });

  look('it folds to its icons, and stays that way', '/slow/#Acme', async (ui) => {
    const { page } = ui;
    const width = () => page.locator('.rail').evaluate((e) => e.offsetWidth);
    const tip = page.locator('.tip');
    const pieces = ui.menu.getByRole('link', { name: 'Pieces' });
    // the picture of Studio on its way has a menu as well
    await ui.says(ui.heading, 'Slow');
    assert.equal(await width(), 272);
    assert.equal(await pieces.getAttribute('data-tip'), null);
    // from the keyboard
    await ui.button('Fold the menu').focus();
    await page.keyboard.press('Enter');
    assert.equal(await width(), 65);
    assert.equal(await page.evaluate(() => localStorage.getItem('lotaki-studio-slim')), 'slim');
    // everything has a name when you point at it
    await ui.menu.getByRole('link', { name: 'Slow' }).hover();
    await ui.says(tip, /^Slow$/);
    await pieces.hover();
    await ui.says(tip, 'Pieces, 3 waiting');
    await ui.scope('Tenant').hover();
    await ui.says(tip, /^Acme$/);
    await ui.button('Go to').first().hover();
    await ui.says(tip, 'Go to');
    await ui.button('Pause motion').hover();
    await ui.says(tip, 'Pause motion');
    // the lists still open, and in a branch it says which one
    await ui.scope('Tenant').click();
    await ui.button('Globex').waitFor();
    await ui.button('new-pricing').first().click();
    await ui.button('Go to').first().hover();
    await ui.scope('Tenant').hover();
    await ui.says(tip, /^Acme, in new-pricing$/);
    // the words at the foot are a button now, which brings them back
    await ui.button('Everything in here is made up').click();
    assert.equal(await width(), 272);
    await ui.says(page.locator('.rail .rf p'), 'made up for the tests');
    // while the page has the whole window, there's nothing to fold
    await ui.button('Fold the menu').click();
    await ui.menu.getByRole('link', { name: 'Tall' }).click();
    await ui.button('Use the whole window').click();
    assert.match(await page.locator('.app-shell').getAttribute('class'), /^app-shell full fills$/);
  }, WIDE);

  look('in a low window the page you are on is in view', '/lost-file/#Acme', async (ui) => {
    const { page } = ui;
    const inView = () =>
      page.locator('.rail nav').evaluate((nav) => {
        const [box, one] = [nav, nav.querySelector('[aria-current]')].map((e) => e.getBoundingClientRect());
        return nav.scrollHeight > nav.clientHeight && one.top >= box.top - 1 && one.bottom <= box.bottom + 1;
      });
    await ui.menu.waitFor();
    await ui.scope('Branch').waitFor();
    await page.waitForTimeout(200);
    assert.equal(await inView(), true);
    // its two buttons share a line
    const lines = await page.locator('.rail .mo').evaluateAll((all) => all.map((e) => e.getBoundingClientRect().top));
    assert.equal(lines.length, 2);
    assert.equal(lines[0], lines[1]);
    // the menu needs the room, so what it says about the data is at the foot of the page
    assert.equal(await page.locator('.rail .rf p').isVisible(), false);
    assert.equal(await page.locator('.stage .rf').isVisible(), true);
    await page.keyboard.press('Control+k');
    await ui.button('Go to the pieces').click();
    await ui.says(ui.heading, 'Pieces.');
    assert.equal(await inView(), true);
    // it stays in view when there's less room, and not when you scrolled away from it
    const resize = async (height) => {
      await page.setViewportSize({ width: 1440, height });
      await page.waitForTimeout(200);
    };
    await resize(900);
    await resize(400);
    assert.equal(await inView(), true);
    await page.locator('.rail nav').evaluate((nav) => (nav.scrollTop = nav.scrollTop ? 0 : 9999));
    await page.waitForTimeout(200);
    assert.equal(await inView(), false);
    await resize(410);
    assert.equal(await inView(), false);
  }, { viewport: { width: 1440, height: 420 }, expected: ON_PURPOSE });

  look('it is still folded on the next visit, and the line beside it is a handle', '/slow/#Acme', async (ui) => {
    const { page } = ui;
    await ui.says(ui.heading, 'Slow');
    const width = () => page.locator('.rail').evaluate((e) => e.offsetWidth);
    const pull = async (from, ...to) => {
      await page.mouse.move(from, 400);
      await page.mouse.down();
      for (const x of to) await page.mouse.move(x, 400);
      await page.mouse.up();
    };
    assert.equal(await width(), 65);
    // a click
    await pull(65);
    assert.equal(await width(), 272);
    // a small pull that isn't one or the other, and then a real one
    await pull(272, 262);
    assert.equal(await width(), 272);
    await pull(272, 262, 200);
    assert.equal(await width(), 65);
    // the wrong way
    await pull(65, 20);
    assert.equal(await width(), 65);
    await pull(65, 120);
    assert.equal(await width(), 272);
    // the other button of the mouse does nothing
    await page.mouse.move(272, 400);
    await page.mouse.down({ button: 'right' });
    await page.mouse.up({ button: 'right' });
    assert.equal(await width(), 272);
  }, { ...WIDE, kept: { 'lotaki-studio-slim': 'slim' } });

  look('how many things wait, until none do', '/slow/#Acme', async (ui) => {
    const { page } = ui;
    const badge = ui.menu.locator('em');
    for (const left of [3, 2, 1]) {
      await ui.says(badge, `${left} waiting`);
      await ui.button('Decide').click();
    }
    await badge.waitFor({ state: 'detached' });
    await ui.says(ui.said, 'Decided.');
    await ui.button('Fold the menu').click();
    await ui.menu.getByRole('link', { name: 'Pieces' }).hover();
    await ui.says(page.locator('.tip'), /^Pieces$/);
  });

  look('a phone has the first pages in a bar at the bottom', '/slow/#Acme', async (ui) => {
    const { page } = ui;
    const bar = page.getByRole('navigation', { name: 'First pages' });
    const menu = ui.button(/^Menu$/);
    const marked = () =>
      bar.evaluate((e) => [...e.children].filter((c) => c.matches('[aria-current], .on')).map((c) => c.querySelector('span').textContent));
    await ui.says(bar.getByRole('link', { name: 'Pieces' }).locator('em'), '3 waiting');
    // a short name is there in full
    const name = ui.scope('Acme').locator('span').first();
    assert.ok(await name.evaluate((e) => e.scrollWidth <= e.clientWidth), 'the tenant is cut off');
    const first = await bar.getByRole('link').evaluateAll((all) => all.map((a) => a.pathname));
    await menu.click();
    const all = await ui.menu.getByRole('link').evaluateAll((all) => all.map((a) => a.pathname));
    assert.deepEqual(first, all.slice(0, 4));
    assert.ok(all.length > 4);
    assert.deepEqual(await marked(), ['Menu']);
    await menu.click();
    await ui.menu.waitFor({ state: 'hidden' });
    await bar.getByRole('link', { name: 'Pieces' }).click();
    await ui.says(ui.heading, 'Pieces.');
    assert.deepEqual(await marked(), ['Pieces']);
    // a page that's only in the menu
    const far = all.find((at) => !first.includes(at) && !/^\/(tools|yard)\//.test(at));
    await menu.click();
    await ui.menu.locator(`a[href^="${far}"]`).click();
    await page.waitForFunction((at) => location.pathname === at, far);
    assert.deepEqual(await marked(), ['Menu']);
    // nothing at the end of a page is under the bar
    await page.evaluate(() => scrollTo(0, document.body.scrollHeight));
    const [end, top] = await page.evaluate(() => [
      document.querySelector('.stage .rf').getBoundingClientRect().bottom,
      document.querySelector('.dock').getBoundingClientRect().top,
    ]);
    assert.ok(end <= top, `${end} is under ${top}`);
  }, PHONE);

  look('with less room the menu is its icons, and opens over the page', '/slow/#Acme', async (ui) => {
    const { page } = ui;
    const widths = () =>
      page.evaluate(() => ['.rail', '.stage'].map((c) => document.querySelector(c).offsetWidth));
    const folded = [65, 835];
    const over = [272, 835];
    await ui.says(ui.heading, 'Slow');
    assert.deepEqual(await widths(), folded);
    const wide = ui.button('Widen the menu');
    await wide.click();
    assert.deepEqual(await widths(), over);
    // a click beside it, Escape, its own button and a page all close it
    await page.mouse.click(600, 400);
    assert.deepEqual(await widths(), folded);
    await wide.click();
    await ui.menu.getByRole('link', { name: 'Slow' }).focus();
    await page.keyboard.press('Escape');
    assert.deepEqual(await widths(), folded);
    await wide.click();
    await ui.button('Fold the menu').click();
    assert.deepEqual(await widths(), folded);
    await wide.click();
    await ui.scope('Tenant').click();
    await ui.button('Globex').click();
    await page.waitForFunction(() => location.hash === '#Globex');
    assert.deepEqual(await widths(), folded);
    await wide.click();
    await ui.menu.getByRole('link', { name: 'Pieces' }).click();
    await ui.says(ui.heading, 'Pieces.');
    assert.deepEqual(await widths(), folded);
    // none of that is what you chose for a wide window, and coming back finds it closed
    await wide.click();
    await page.setViewportSize({ width: 1200, height: 900 });
    await page.waitForFunction(() => document.querySelector('.stage').offsetWidth === 1200 - 272);
    assert.equal(await page.evaluate(() => localStorage.getItem('lotaki-studio-slim')), null);
    // the page hears about a new width with the next frame, and two of them too close together are none
    await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
    await page.setViewportSize({ width: 900, height: 900 });
    await page.waitForFunction(() => document.querySelector('.rail').offsetWidth === 65);
  }, { viewport: { width: 900, height: 900 } });

  look('on a phone', '/slow/#Acme', async (ui) => {
    const { page } = ui;
    const menu = ui.button(/^Menu$/);
    await ui.says(page.locator('.stage .rf'), 'made up for the tests');
    assert.equal(await ui.menu.isVisible(), false);
    await menu.click();
    assert.equal(await menu.getAttribute('aria-expanded'), 'true');
    await ui.menu.getByRole('link', { name: 'Slow' }).focus();
    await page.keyboard.press('a');
    await page.keyboard.press('Escape');
    await ui.menu.waitFor({ state: 'hidden' });
    assert.equal(await isFocused(menu), true);
    // where you are is on top, and going somewhere else from there closes the menu too
    await menu.click();
    await ui.scope('Acme').click();
    await ui.button('Globex').click();
    await ui.menu.waitFor({ state: 'hidden' });
    await menu.click();
    await ui.menu.getByRole('link', { name: 'Pieces' }).click();
    await ui.says(ui.heading, 'Pieces.');
    await ui.menu.waitFor({ state: 'hidden' });
    // the same page at another place closes it too
    await menu.click();
    await ui.menu.getByRole('link', { name: 'Slow' }).click();
    await ui.says(ui.heading, 'Slow');
    await menu.click();
    await ui.scope('main').click();
    await ui.link('New branch').click();
    await ui.menu.waitFor({ state: 'hidden' });
    assert.equal(await ui.at(), '/slow/#Globex/new');
    await ui.button('Go to').click();
    await page.getByRole('dialog').waitFor();
    await page.keyboard.press('Escape');
    await menu.click();
    await ui.menu.getByRole('link', { name: 'Pieces' }).click();
    await ui.says(ui.heading, 'Pieces.');
    // there's no tip for a finger
    await page.locator('summary[aria-label="Another box"]').tap();
    await page.waitForTimeout(500);
    assert.equal(await page.locator('.tip').count(), 0);
  }, PHONE);

  look('with a keyboard alone you see where you are', '/slow/#Acme', async (ui) => {
    const { page } = ui;
    await ui.says(page.locator('#answer'), 'Hello');
    const seen = [];
    for (let i = 0; i < 60; i++) {
      await page.keyboard.press('Tab');
      const stop = await page.evaluate(() => {
        const e = document.activeElement;
        const { outlineStyle, outlineWidth } = getComputedStyle(e);
        return {
          end: e === document.body,
          name: e.textContent.trim() || e.className,
          ring: outlineStyle !== 'none' && parseFloat(outlineWidth) >= 2 && e.offsetWidth > 0,
        };
      });
      if (stop.end) break;
      seen.push(stop);
    }
    assert.ok(seen.length > 20);
    assert.deepEqual(seen.filter((s) => !s.ring), []);
    assert.match(seen[0].name, /Skip to the page/);
    await page.locator('.skip').focus();
    await page.keyboard.press('Enter');
    assert.equal(await ui.focus(), 'main');
    assert.equal(await ui.at(), '/slow/#Acme');
  });
});

describe('an app', { concurrency: 6 }, () => {
  const names = (ui) =>
    ui.page.locator('.rail nav').getByRole('link').evaluateAll((all) => all.map((a) => a.querySelector('span').textContent));
  const inRail = (ui, name) => ui.page.locator('.rail').getByRole('link', { name, exact: true });
  const bar = (ui) => ui.page.getByRole('navigation', { name: 'First pages' });

  look('it is one line in the menu, and has the menu for itself inside', '/pieces/#Acme/deep/in?fail=', async (ui) => {
    const { page } = ui;
    await ui.says(ui.heading, 'Pieces.');
    assert.equal((await names(ui)).filter((n) => /Tools|Saws|Files|Glue|Sealed/.test(n)).join(), 'Tools');
    // the first page you may see, not the first there is
    assert.equal(await inRail(ui, 'Tools').getAttribute('href'), '/tools/saws/#Acme');
    await inRail(ui, 'Tools').click();
    await ui.says(ui.heading, 'Saws');
    assert.equal(await page.title(), 'Saws | Tools | Outside Studio');
    assert.deepEqual(await names(ui), ['Saws', 'Files', 'Glue']);
    await page.getByRole('navigation', { name: 'Tools' }).waitFor();
    await ui.says(inRail(ui, /^Files/), '7');
    // a page from the plugin that needs this one
    await page.locator('.rail nav').getByRole('link', { name: 'Glue' }).click();
    await ui.says(page.locator('.stage .nt'), 'In Tools');
    assert.equal(await ui.at(), '/tools/glue/#Acme');
    // back is where you were, and in it
    await inRail(ui, 'Back to Pieces').click();
    await ui.says(ui.heading, 'Pieces.');
    assert.match(await ui.at(), /^\/pieces\/#Acme\/deep\/in/);
    await page.goBack();
    await ui.says(page.locator('.stage .nt'), 'In Tools');
  });

  look('its own address is its first page', '/tools/#Acme', async (ui) => {
    const { page } = ui;
    await ui.says(ui.heading, 'Saws');
    assert.equal(await page.title(), 'Tools | Outside Studio');
    assert.deepEqual(await names(ui), ['Saws', 'Files', 'Glue']);
    // you came straight here, so out is the first page of Studio
    assert.equal(await inRail(ui, 'Back to Slow').getAttribute('href'), '/slow/#Acme');
    // nothing you had open goes to another tenant
    await page.goto('/slow/#Acme/deep');
    await ui.says(page.locator('#place'), 'deep');
    await inRail(ui, 'Tools').click();
    await ui.scope('Tenant').click();
    await ui.button('a@b/c').click();
    await ui.says(ui.scope('Tenant'), 'a@b/c');
    assert.equal(await inRail(ui, 'Back to Slow').getAttribute('href'), '/slow/#a%40b%2Fc');
  });

  look('what waits in it, waits in its line', '/slow/?fail=waits#Acme', async (ui) => {
    const { page } = ui;
    await ui.says(inRail(ui, /^Tools/).locator('em'), '3 waiting');
    await ui.button('Fold the menu').click();
    await inRail(ui, /^Tools/).hover();
    await ui.says(page.locator('.tip'), 'Tools, 3 waiting');
    await page.goto('/tools/files/#Acme');
    await ui.says(page.locator('.stage .nt'), 'Found');
    await inRail(ui, 'Back to Slow').hover();
    await ui.says(page.locator('.tip'), 'Back to Slow');
  });

  look('without the right to it, none of it is there', '/slow/#Globex', async (ui) => {
    const { page } = ui;
    await ui.says(page.locator('#answer'), 'Hello from Globex');
    assert.ok(!(await names(ui)).includes('Tools'));
    await ui.button('Go to').click();
    assert.equal(await page.getByRole('dialog').getByRole('button', { name: /^Saws/ }).count(), 0);
    await page.keyboard.press('Escape');
    await page.goto('/tools/files/#Globex');
    await ui.says(page.locator('.crash'), "You can't open this in Globex.");
    await page.goto('/tools/#Globex');
    await ui.says(page.locator('.crash'), "You can't open this in Globex.");
    // nor a page in it that asks for more
    await page.goto('/tools/sealed/#Acme');
    await ui.says(ui.heading, 'Sealed.');
    await ui.says(page.locator('.crash'), "You can't open this in Acme.");
  });

  look('the commands find its pages by its name too', '/slow/#Acme', async (ui) => {
    const { page } = ui;
    await ui.says(ui.heading, 'Slow');
    await page.keyboard.press('Control+k');
    await ui.field.fill('tools');
    const found = page.getByRole('dialog').locator('li button');
    assert.deepEqual(await found.evaluateAll((all) => all.map((b) => b.innerText.split('\n').filter(Boolean).slice(0, 2).join(' in '))), [
      'Saws in Tools', 'Files in Tools', 'Glue in Tools',
    ]);
    await ui.field.fill('glue');
    await page.keyboard.press('Enter');
    await ui.says(page.locator('.stage .nt'), 'In Tools');
    assert.equal(await ui.at(), '/tools/glue/#Acme');
  });

  look('turned off, its pages say so and the menu is the usual one', '/tools/files/#Acme', async (ui) => {
    await ui.says(ui.heading, 'Turned off.');
    await ui.says(ui.page.locator('.crash'), 'This page is part of Tools.');
    assert.ok((await names(ui)).includes('Slow'));
    await ui.page.goto('/tools/#Acme');
    await ui.says(ui.heading, 'Turned off.');
    // what the other plugin adds went with it, and says why
    await ui.page.goto('/tools/glue/#Acme');
    await ui.says(ui.page.locator('.crash'), 'This page is part of Branches. It needs Tools, which is off.');
    await ui.button('Turn it on').click();
    await ui.says(ui.page.locator('.stage .nt'), 'In Tools');
    assert.deepEqual(await names(ui), ['Saws', 'Files', 'Glue']);
  }, { kept: { 'lotaki-studio-off': 'tools' } });

  look('an app without a page of its own is back with the plugin that has one', '/yard/#Acme', async (ui) => {
    await ui.says(ui.heading, 'Turned off.');
    await ui.says(ui.page.locator('.crash'), 'This page is part of Branches. You turned it off.');
    assert.ok(!(await names(ui)).includes('Yard'));
    await ui.button('Turn it on').click();
    await ui.says(ui.page.locator('.stage .nt'), 'Found');
    assert.deepEqual(await names(ui), ['Gate']);
  }, { kept: { 'lotaki-studio-off': 'branches' } });

  look('with nothing else on, there is no way back', '/#Acme', async (ui) => {
    await ui.says(ui.heading, 'Saws');
    assert.deepEqual(await names(ui), ['Saws', 'Files']);
    assert.equal(await inRail(ui, /^Back/).count(), 0);
  }, { kept: { 'lotaki-studio-off': 'trouble' } });

  look('on a phone the bar at the bottom is the one of the app', '/slow/#Acme/deep', async (ui) => {
    const { page } = ui;
    await ui.button(/^Menu$/).click();
    await page.locator('.rail nav').getByRole('link', { name: 'Tools' }).click();
    await ui.says(ui.heading, 'Saws');
    assert.deepEqual(await bar(ui).getByRole('link').evaluateAll((all) => all.map((a) => a.querySelector('span').textContent)), ['Back', 'Saws', 'Files', 'Glue']);
    await bar(ui).getByRole('link', { name: 'Glue' }).click();
    await ui.says(page.locator('.stage .nt'), 'In Tools');
    await bar(ui).getByRole('link', { name: 'Back to Slow' }).click();
    await ui.says(page.locator('#place'), 'deep');
  }, PHONE);
});

describe('the whole window', { concurrency: 6 }, () => {
  look('for one page, until you go to another', '/tall/#Acme@new-pricing', async (ui) => {
    const { page } = ui;
    const bar = page.locator('#bar');
    const long = page.locator('#long');
    const height = () => page.evaluate(() => document.documentElement.scrollHeight);
    await bar.waitFor();
    // what's in the page scrolls, and the page doesn't
    assert.equal(await height(), 900);
    const before = (await long.boundingBox()).width;
    await ui.button('Use the whole window').click();
    assert.equal(await page.locator('.rail').isVisible(), false);
    assert.equal(await bar.isVisible(), false);
    assert.equal(await height(), 900);
    assert.ok((await long.boundingBox()).width > before + 250);
    // the heading is still there for a screen reader, and takes no room
    assert.equal(await page.locator('.hd1').evaluate((e) => e.offsetHeight), 1);
    await ui.says(ui.heading, 'Tall.');
    // the address can change inside the page
    await page.evaluate(() => (location.hash = '#Acme@new-pricing/further'));
    assert.equal(await page.locator('.rail').isVisible(), false);
    await page.keyboard.press('Control+k');
    await ui.button('Go to the pieces').click();
    await ui.says(ui.heading, 'Pieces.');
    await ui.menu.waitFor();
    await page.goBack();
    await ui.says(ui.heading, 'Tall.');
    assert.equal(await ui.menu.isVisible(), true);
    await ui.button('Use the whole window').click();
    await ui.button('Bring the menu back').click();
    await ui.menu.waitFor();
  }, WIDE);

  look('a page that crashes in it gives you the menu back', '/crash/#Acme', async (ui) => {
    const { page } = ui;
    await ui.says(page.getByRole('alert'), "Crash stopped working. It's part of Trouble, and the rest of Studio carries on.");
    await ui.button('Try again').click();
    await ui.says(page.getByRole('alert'), 'Crash stopped working.');
    // another place in the page is another try
    await page.evaluate(() => {
      globalThis.mended = true;
      location.hash = '#Acme/further';
    });
    await ui.says(ui.heading, 'Mended');
    await ui.button('Whole window').click();
    await ui.menu.waitFor({ state: 'hidden' });
    await ui.button('Break it').click();
    await page.locator('.crash').waitFor();
    await ui.menu.getByRole('link', { name: 'Slow' }).click();
    await ui.says(ui.heading, 'Slow');
  }, { expected: ON_PURPOSE });

  look('it does nothing where there is no page to give it to', '/tall/#Umbrella', async (ui) => {
    await ui.says(ui.heading, 'Not yours to open.');
    assert.equal(await ui.page.locator('.full').count(), 0);
  });

  look('a file that did not load can be asked for again', '/lost-file/#Acme', async (ui) => {
    await ui.says(ui.page.getByRole('alert'), 'Lost file stopped working.');
    await ui.button('Try again').click();
    await ui.says(ui.page.locator('.vw'), 'Found');
  }, { expected: ON_PURPOSE });

  look('a broken box or cell leaves the page standing', '/boxes/#Acme', async (ui) => {
    const { page } = ui;
    await ui.says(page.getByRole('region', { name: 'Broken box' }), 'stopped working');
    await ui.says(page.getByRole('region', { name: 'Fine box' }), 'Found');
    // one that's called what its plugin is called doesn't name it twice
    await ui.says(page.getByRole('region', { name: 'Trouble' }), 'Trouble stopped working. The rest of Studio carries on.');
    // a cell that can't be drawn shows the plain value
    await ui.says(page.locator('p'), '1 cell, 1,200 rows: plain');
    assert.equal(await page.locator('.crash').count(), 2);
  }, { expected: ON_PURPOSE });

  look('a plugin gets the shared styles of the ones it needs', '/pieces/#Acme', async (ui) => {
    await ui.says(ui.heading, 'Pieces.');
    const [box] = await ui.page.locator('.vw > .from').evaluateAll((all) => all.map((e) => ({ ...e.dataset })));
    assert.deepEqual(box, { plugin: 'branches', share: 'branches trouble tools' });
  });
});

describe('what this browser keeps', { concurrency: 4 }, () => {
  const all = (page) => page.locator('#all-kept').textContent();
  const steps = async (ui) => {
    const { page } = ui;
    await ui.button('Keep a word').click();
    await becomes(page, 'word', 'kept');
    assert.match(await all(page), /lotaki-studio-word/);
    assert.doesNotMatch(await all(page), /else/);
    await ui.button('Forget the word').click();
    await becomes(page, 'word', '');
    assert.equal(await all(page), '');
  };
  look('a word is kept and forgotten, and every part hears of it', '/pieces/#Acme', async (ui) => {
    await steps(ui);
    assert.equal(await ui.page.evaluate(() => localStorage.getItem('else')), 'stays');
  }, { kept: { else: 'stays' } });
  look('also where the browser blocks its storage', '/pieces/#Acme', steps, {
    first: ({ page }) =>
      page.addInitScript(() =>
        Object.defineProperty(window, 'localStorage', {
          get() {
            throw new DOMException('Not allowed', 'SecurityError');
          },
        }),
      ),
  });
  look('movement you paused stays paused', '/pieces/#Acme', async (ui) => {
    await becomes(ui.page, 'moves', 'still');
    await ui.button('Play motion').click();
    await becomes(ui.page, 'moves', 'moving');
  }, { kept: { 'lotaki-studio-motion': 'still' } });

  look('a message can have a button, and waits while you are at it', '/pieces/#Acme', async (ui) => {
    const { page } = ui;
    const back = ui.button('Take it back');
    const empty = () => page.waitForFunction(() => !document.querySelector('.said').textContent);
    await ui.says(ui.heading, 'Pieces.');
    // from here time only goes on when the test says so, however slow the computer is
    await page.clock.pauseAt(await page.evaluate(() => Date.now() + 60_000));
    await ui.button('Keep a word').click();
    await ui.says(ui.said, 'The word is kept.');
    // longer than words alone, because you have to get there
    await page.clock.fastForward(7000);
    assert.equal(await back.count(), 1);
    await page.clock.fastForward(6000);
    await empty();
    await ui.button('Keep a word').click();
    await back.hover();
    await page.clock.fastForward(20000);
    assert.equal(await back.count(), 1);
    await page.mouse.move(400, 100);
    await page.clock.fastForward(13000);
    await empty();
    await becomes(page, 'word', 'kept');
    // a pointer that was there already isn't somebody who reads it
    const { x, y } = await ui.said.boundingBox();
    await page.mouse.move(x + 20, y + 10);
    await ui.button('Keep a word').press('Enter');
    await ui.says(ui.said, 'The word is kept.');
    await page.waitForFunction(() => document.querySelector('.said').matches(':hover'));
    await page.clock.fastForward(13000);
    await empty();
    await ui.button('Keep a word').press('Enter');
    await back.focus();
    await page.clock.fastForward(20000);
    await page.keyboard.press('Enter');
    await becomes(page, 'word', '');
    await empty();
    assert.equal(await ui.focus(), 'main');
  }, { first: ({ page }) => page.clock.install() });

  look('the list opens again right after it closed', '/pieces/#Acme', async (ui) => {
    await ui.says(ui.heading, 'Pieces.');
    await ui.page.keyboard.press('Control+k');
    await ui.field.fill('look at the');
    const open = await ui.page.evaluate(async () => {
      const list = document.querySelector('.cmd');
      list.querySelector('li button').click();
      while (list.open) await null;
      dispatchEvent(new KeyboardEvent('keydown', { key: 'k', ctrlKey: true }));
      // long enough for the browser to say that it closed
      await new Promise((done) => setTimeout(done, 300));
      return list.open;
    });
    assert.equal(open, true);
  }, { expected: ON_PURPOSE });

  look('commands can be made from what is in another point', '/pieces/#Acme', async (ui) => {
    await ui.says(ui.heading, 'Pieces.');
    await ui.page.keyboard.press('Control+k');
    await ui.field.fill('look at the');
    await ui.page.waitForFunction(() => document.querySelectorAll('.cmd li').length === 3);
    await ui.button(/Look at the fine box/).click();
    await ui.says(ui.heading, 'Boxes');
  }, { expected: ON_PURPOSE });
});

describe('motion', { concurrency: 6 }, () => {
  const moving = (page) =>
    page.evaluate(() =>
      [...document.querySelectorAll('.app-shell, .app-shell *')].filter((e) => {
        const { animationName, animationDuration, transitionDuration } = getComputedStyle(e);
        const long = (all) => all.split(', ').some((t) => parseFloat(t) > 0.01);
        return (animationName !== 'none' && long(animationDuration)) || long(transitionDuration);
      }).length,
    );

  look('you can pause everything and play it again', '/pieces/#Acme', async (ui) => {
    const { page } = ui;
    const ticks = async () => +(await page.locator('#ticks').textContent());
    await ui.says(ui.heading, 'Pieces.');
    await page.waitForFunction(() => +document.getElementById('ticks').textContent > 3);
    assert.ok((await moving(page)) > 0);
    await ui.button('Pause motion').click();
    await becomes(page, 'moves', 'still');
    assert.equal(await page.locator('#heard').textContent(), 'off');
    assert.equal(await moving(page), 0);
    const before = await ticks();
    await page.waitForTimeout(300);
    assert.equal(await ticks(), before);
    await ui.button('Play motion').click();
    await becomes(page, 'heard', 'on');
    await page.waitForFunction((before) => +document.getElementById('ticks').textContent > before, before);
    // and it goes along when your computer changes its mind
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await becomes(page, 'moves', 'still');
    await page.emulateMedia({ reducedMotion: 'no-preference' });
    await becomes(page, 'moves', 'moving');
  });

  look('nothing moves for someone who asked for that', '/pieces/#Acme', async (ui) => {
    await ui.says(ui.heading, 'Pieces.');
    await becomes(ui.page, 'moves', 'still');
    assert.equal(await moving(ui.page), 0);
    // there's nothing to pause
    assert.equal(await ui.button('Pause motion').or(ui.button('Play motion')).count(), 0);
  }, { reducedMotion: 'reduce' });
});

describe('the shared pieces', { concurrency: 6 }, () => {
  look('a tip', '/pieces/#Acme', async (ui) => {
    const { page } = ui;
    const tip = page.locator('.tip');
    const box = () => tip.boundingBox();
    const gone = () => tip.waitFor({ state: 'detached' });
    const other = ui.button('Revoke billing');
    const pick = page.locator('summary[data-tip="Another"]');
    await pick.hover();
    await ui.says(tip, 'Another');
    const under = await pick.boundingBox();
    assert.ok((await box()).y > under.y);
    await page.keyboard.press('a');
    assert.equal(await tip.count(), 1);
    await page.keyboard.press('Escape');
    await gone();
    // from one to the other
    await ui.heading.hover();
    await pick.hover();
    await tip.waitFor();
    await other.hover();
    await ui.says(tip, 'Revoke');
    // over the button when there's room, and inside the window at its edge
    await page.evaluate(() => {
      document.querySelector('.far').style.cssText = 'position: fixed; right: 0; top: 400px';
    });
    await ui.heading.hover();
    await gone();
    await other.hover();
    await tip.waitFor();
    const at = await box();
    assert.ok(at.y < 400 && at.x + at.width <= 1440);
    // a button that goes away before its tip comes
    await ui.heading.hover();
    await gone();
    // in one go, because the tip is there in no time. The browser only gets to the mouse after it was due
    await other.evaluate((button) => {
      button.dispatchEvent(new PointerEvent('pointerover', { bubbles: true }));
      document.querySelector('.far').remove();
      const end = performance.now() + 600;
      while (performance.now() < end);
    });
    await page.waitForTimeout(300);
    assert.equal(await tip.count(), 0);
    // with the keyboard it's there at once, and it goes with the focus
    await page.locator('.skip').focus();
    await page.keyboard.press('Tab');
    await ui.says(tip, 'Fold the menu');
    await page.keyboard.press('Tab');
    await gone();
    await page.keyboard.press('Shift+Tab');
    await ui.says(tip, 'Fold the menu');
    await page.mouse.wheel(0, 200);
    await page.mouse.click(700, 500);
    await gone();
  });

  look('the classes every screen can use', '/pieces/#Acme', async (ui) => {
    const { page } = ui;
    const style = (of, name) => page.locator(of).evaluate((e, name) => getComputedStyle(e)[name], name);
    assert.equal(await style('.vw .bk', 'minHeight'), '36px');
    assert.equal(await style('.vw .bk', 'textDecorationLine'), 'none');
    assert.equal(await style('.vw .lk', 'textDecorationLine'), 'underline');
    assert.match(await style('.vw .pfk', 'fontFamily'), /mono/i);
  });

  look('a button with a box under it', '/pieces/#Acme', async (ui) => {
    const { page } = ui;
    const button = page.locator('summary[aria-label="Pick some"]');
    await button.click();
    await becomes(page, 'log', 'opened');
    await page.getByRole('checkbox', { name: 'One' }).check();
    await page.getByRole('checkbox', { name: 'Two' }).check();
    await becomes(page, 'picked', 'One, Two');
    await page.getByRole('checkbox', { name: 'One' }).uncheck();
    await becomes(page, 'picked', 'Two');
    await page.keyboard.press('Escape');
    await becomes(page, 'log', 'closed');
    assert.equal(await isFocused(button), true);
    await button.click();
    await page.locator('#picked').click();
    await becomes(page, 'log', 'closed');
    // one that doesn't care when it opens
    await page.locator('summary[aria-label="Another box"]').click();
    await ui.says(page.locator('.wide h3'), 'Nothing to pick');
  });

  look('choices, a slider and code', '/pieces/#Acme', async (ui) => {
    const { page } = ui;
    const sides = page.getByRole('group', { name: 'Sides' });
    const pressed = (group) => page.getByRole('group', { name: group, exact: true }).locator('[aria-pressed=true]').textContent();
    assert.equal(await sides.getByRole('button', { name: 'Middle' }).isDisabled(), true);
    await page.getByRole('group', { name: 'Two' }).getByRole('button', { name: 'B' }).click();
    assert.equal(await pressed('Two'), 'B');
    assert.equal(await pressed('Results'), 'Second');
    await page.getByRole('button', { name: 'First fast' }).click();
    assert.equal(await pressed('Results'), 'Firstfast');
    await sides.getByRole('button', { name: 'Right' }).click();
    assert.equal(await pressed('Sides'), 'Right');
    await page.getByRole('slider', { name: 'Budget' }).fill('4');
    await ui.says(page.locator('output'), '4,000 steps');
    assert.equal(await page.getByRole('slider').getAttribute('aria-valuetext'), '4,000 steps');
    const code = page.getByRole('group', { name: 'Marked code' });
    assert.equal(await code.innerHTML(), '<code><b>table</b> ticket <i># note</i> <u>gone</u></code>');
    assert.equal(await page.getByRole('group', { name: 'Plain code' }).textContent(), 'select 1');
  });

  look('a box that scrolls says on which side there is more', '/tall/#Acme', async (ui) => {
    const { page } = ui;
    const long = page.locator('#long');
    const more = (words) =>
      page.waitForFunction((words) => document.querySelector('#long').parentElement.dataset.more === words, words);
    await long.waitFor();
    await more('down right');
    await long.evaluate((e) => e.scrollTo(500, 500));
    await more('up down left right');
    await long.evaluate((e) => e.scrollTo(9999, 9999));
    await more('up left');
    // it notices what grows by itself
    await long.evaluate((e) => (e.firstElementChild.style.cssText = 'height: 5000px'));
    await more('up down');
    await page.goto('/pieces/#Acme');
    // what's open in a list comes into view, and a list that shows it already stays put
    const view = page.locator('#view');
    const top = () => view.evaluate((e) => e.scrollTop);
    assert.equal(await top(), 0);
    await ui.button('Further down').click();
    assert.ok((await top()) > 100);
    await ui.button('Further down').click();
    await ui.button('Further down').click();
  });

  look('a short list to pick from', '/pieces/#Acme', async (ui) => {
    const { page } = ui;
    const button = ui.button(/^Color/);
    const list = page.locator('.pkr');
    const at = () => page.locator('.pko.at').textContent();
    const pick = async (...keys) => {
      for (const key of keys) await page.keyboard.press(key);
    };
    assert.equal(await button.getAttribute('aria-label'), 'Color: Pick one');
    await button.click();
    assert.deepEqual(await list.locator('h3').allTextContents(), ['Warm', 'Cold']);
    assert.equal(await list.locator('input').count(), 0);
    await button.click();
    await list.waitFor({ state: 'detached' });
    // the arrows open it, and other keys are left alone
    await pick('a');
    assert.equal(await list.count(), 0);
    await pick('ArrowDown');
    assert.equal(await at(), 'Red');
    await pick('ArrowUp', 'ArrowDown', 'ArrowDown', 'ArrowDown');
    assert.equal(await at(), 'Bluesea');
    // a letter goes to the next name that starts with it, and round again
    await pick('o');
    assert.equal(await at(), 'Orange');
    await pick('x');
    assert.equal(await at(), 'Red');
    await pick('Shift', 'b', ' ');
    await list.waitFor({ state: 'detached' });
    assert.equal(await button.getAttribute('aria-label'), 'Color: Blue');
    assert.equal(await isFocused(button), true);
    await pick('ArrowUp');
    assert.equal(await at(), 'Bluesea');
    await pick('Escape');
    await becomes(page, 'log', 'no color');
    await button.click();
    await list.getByRole('option', { name: 'Red' }).hover();
    assert.equal(await at(), 'Red');
    // what's in it stays in it
    await list.locator('h3').first().click();
    await list.locator('h3').first().dblclick();
    await list.locator('h3').first().click({ button: 'right' });
    await list.getByRole('option', { name: 'Red' }).click();
    assert.equal(await button.getAttribute('aria-label'), 'Color: Red');
    // a press somewhere else
    await button.click();
    await page.locator('#picked').evaluate((e) => e.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true })));
    await list.waitFor({ state: 'detached' });
    // one that's open from the start
    await ui.button('Change it here').click();
    await list.waitFor();
    await pick('Tab');
    await list.waitFor({ state: 'detached' });
    await ui.button('Change it here').click();
    await pick('Enter');
    assert.equal(await list.count(), 0);
  });

  look('a long list to search in', '/pieces/#Acme', async (ui) => {
    const { page } = ui;
    const button = ui.button(/^Row/);
    const list = page.locator('.pkr');
    const options = list.getByRole('option');
    const said = list.getByRole('status');
    await button.scrollIntoViewIfNeeded();
    await button.click();
    // it opens at the one that's picked, in view
    await ui.says(said, '75 of 80. Scroll for more.');
    assert.equal(await list.locator('.at').textContent(), 'Row 60');
    const inside = async () => {
      const [a, b] = [await list.locator('.at').boundingBox(), await list.locator('.pkl').boundingBox()];
      return a.y >= b.y - 1 && a.y + a.height <= b.y + b.height + 1;
    };
    assert.equal(await inside(), true);
    await list.locator('.pkl > div').evaluate((e) => e.scrollTo(0, e.scrollHeight));
    await page.waitForFunction(() => document.querySelectorAll('.pko').length === 80);
    // a small scroll changes nothing
    await list.locator('.pkl > div').evaluate((e) => e.scrollTo(0, 10));
    const field = page.getByRole('combobox', { name: 'Row' });
    await field.fill('row 1');
    await ui.says(said, '11 of 80');
    await page.keyboard.press('PageDown');
    assert.equal(await list.locator('.at').textContent(), 'Row 16');
    await page.keyboard.press('PageUp');
    assert.equal(await list.locator('.at').textContent(), 'Row 1');
    // by what stands next to it too
    await field.fill('ANSWER');
    assert.equal(await options.count(), 1);
    await field.fill('nobody');
    await ui.says(said, 'Nothing matches "nobody".');
    await page.keyboard.press('Enter');
    assert.equal(await list.count(), 1);
    await field.fill('');
    await field.fill('41');
    await page.keyboard.press('Enter');
    assert.equal(await button.getAttribute('aria-label'), 'Row: Row 41');
    // under its button, and over it when there's no room
    const boxes = async () => [await list.boundingBox(), await button.boundingBox()];
    await page.setViewportSize({ width: 1440, height: 500 });
    await button.evaluate((e) => (e.style.cssText = 'position: fixed; top: 0'));
    await button.click();
    const [below, first] = await boxes();
    assert.ok(below.y >= first.y + first.height);
    await page.keyboard.press('Escape');
    await button.evaluate((e) => (e.style.cssText = 'position: fixed; bottom: 0'));
    await button.click();
    const [over, last] = await boxes();
    assert.ok(over.y + over.height <= last.y);
    // another size of the window moves everything, so it closes
    await page.setViewportSize({ width: 1300, height: 500 });
    await list.waitFor({ state: 'detached' });
  });

  look('what you can do with a right-click', '/pieces/#Acme', async (ui) => {
    const { page } = ui;
    const thing = page.locator('#thing');
    const menu = page.getByRole('menu', { name: 'The thing' });
    const focused = () => page.evaluate(() => document.activeElement.querySelector('span')?.textContent);
    const press = async (...keys) => {
      for (const key of keys) await page.keyboard.press(key);
    };
    await thing.click({ button: 'right' });
    assert.equal(await focused(), 'Copy');
    // the part with nothing in it isn't there
    assert.equal(await menu.getByRole('group').count(), 2);
    await ui.says(menu, '1,200');
    await press('ArrowDown');
    assert.equal(await focused(), 'Red');
    await press('ArrowUp', 'ArrowUp');
    assert.equal(await focused(), 'Delete');
    await press('ArrowDown', 'End', 'Home', 'p');
    assert.equal(await focused(), 'Pinned');
    await press('x');
    assert.equal(await focused(), 'Pinned');
    // you can tick more than one thing, so it stays
    await press(' ');
    assert.equal(await menu.getByRole('menuitemcheckbox').getAttribute('aria-checked'), 'true');
    await menu.locator('h3').click({ button: 'right' });
    await press('Escape');
    await becomes(page, 'log', 'back');
    await thing.click({ button: 'right' });
    await press('Tab');
    assert.equal(await menu.count(), 0);
    await thing.click({ button: 'right' });
    await menu.getByRole('menuitem', { name: 'Delete' }).hover();
    assert.equal(await focused(), 'Delete');
    await menu.getByRole('menuitem', { name: 'Red' }).click();
    await becomes(page, 'log', 'red');
    // it stays inside the window
    await page.setViewportSize({ width: 1000, height: 400 });
    await thing.scrollIntoViewIfNeeded();
    const { x, y, width } = await thing.boundingBox();
    await page.mouse.click(x + width - 3, y + 3, { button: 'right' });
    const box = await menu.boundingBox();
    assert.ok(box.x + box.width <= 1000 && box.y + box.height <= 400);
    // the wheel, or a press next to it
    await page.mouse.move(5, 5);
    await page.mouse.wheel(0, 10);
    await becomes(page, 'log', 'away');
  });
});

describe('the theme', { concurrency: 6 }, () => {
  const LIGHT = { colorScheme: 'light' };
  const DARK = { colorScheme: 'dark' };
  const ground = (page) => page.evaluate(() => getComputedStyle(document.documentElement).backgroundColor);
  const [WHITE, BLACK] = ['rgb(247, 247, 248)', 'rgb(28, 28, 30)'];
  const stored = (page) => page.evaluate(() => localStorage.getItem('lotaki-studio-theme'));

  look('it follows your computer until you choose, and again when you choose the same', '/pieces/#Acme', async (ui) => {
    const { page } = ui;
    await becomes(page, 'theme', 'light');
    assert.equal(await ground(page), WHITE);
    await page.emulateMedia(DARK);
    await becomes(page, 'theme', 'dark');
    assert.equal(await ground(page), BLACK);
    // your choice stays when the computer changes its mind
    await ui.button('Light theme').click();
    await becomes(page, 'theme', 'light');
    assert.equal(await ground(page), WHITE);
    assert.equal(await stored(page), 'light');
    await page.emulateMedia(LIGHT);
    await becomes(page, 'theme', 'light');
    // both want light now. Going to dark and back is choosing what the computer has
    await ui.button('Dark theme').click();
    await becomes(page, 'theme', 'dark');
    assert.equal(await stored(page), 'dark');
    await ui.button('Light theme').click();
    await becomes(page, 'theme', 'light');
    assert.equal(await stored(page), '');
    await page.emulateMedia(DARK);
    await becomes(page, 'theme', 'dark');
    // a screen that asked for it can go
    await ui.menu.getByRole('link', { name: 'Tall' }).click();
    await ui.says(ui.heading, 'Tall');
    await ui.button('Light theme').click();
    assert.equal(await ground(page), WHITE);
  }, LIGHT);

  for (const [computer, yours, seen] of [['light', 'dark', BLACK], ['dark', 'light', WHITE], ['dark', 'pink', BLACK]])
    look(`a page starts in your theme: ${yours} on a ${computer} computer`, '/pieces/#Acme', async (ui) => {
      await ui.says(ui.heading, 'Pieces.');
      assert.equal(await ui.page.evaluate(() => window.first), seen);
      assert.equal(await ground(ui.page), seen);
    }, {
      colorScheme: computer,
      kept: { 'lotaki-studio-theme': yours },
      // what's there when the first piece of Studio is, before its code runs
      first: ({ page }) =>
        page.addInitScript(() => {
          new MutationObserver((_, all) => {
            if (!document.querySelector('.studio')) return;
            window.first = getComputedStyle(document.documentElement).backgroundColor;
            all.disconnect();
          }).observe(document, { childList: true, subtree: true });
        }),
    });

  look('the button works in a browser that blocks storage', '/pieces/#Acme', async (ui) => {
    await becomes(ui.page, 'theme', 'light');
    await ui.button('Dark theme').click();
    await becomes(ui.page, 'theme', 'dark');
    assert.equal(await ground(ui.page), BLACK);
  }, {
    ...LIGHT,
    first: ({ page }) =>
      page.addInitScript(() =>
        Object.defineProperty(window, 'localStorage', {
          get() {
            throw new DOMException('Not allowed', 'SecurityError');
          },
        }),
      ),
  });

  look('a folded menu says what the button does, also without motion', '/pieces/#Acme', async (ui) => {
    await ui.button('Dark theme').hover();
    await ui.says(ui.page.locator('.tip, [role=tooltip]'), 'Dark theme');
  }, { ...LIGHT, ...WIDE, reducedMotion: 'reduce', kept: { 'lotaki-studio-slim': 'slim' } });

  for (const theme of [LIGHT, DARK])
    for (const at of ['/pieces/', '/slow/', '/crash/'])
      look(`${at} can be read in ${theme.colorScheme}`, `${at}#Acme`, async (ui) => {
        await ui.page.locator('h1:not(.wait h1), .crash').first().waitFor();
        assert.deepEqual(await weakWords(ui.page), []);
      }, { ...theme, reducedMotion: 'reduce', expected: ON_PURPOSE });
});

describe('the cut paper', { concurrency: 4 }, () => {
  /** A few of the picture's pixels: enough to see whether it changed. */
  const pixels = (page, of = '.main') =>
    page.locator(of).evaluate((from) => {
      const small = Object.assign(document.createElement('canvas'), { width: 60, height: 30 });
      const g = small.getContext('2d');
      g.drawImage(from, 0, 0, 60, 30);
      return [...g.getImageData(0, 0, 60, 30).data];
    });
  /** Waits for the first drawing. On a busy computer that takes longer than any pause you'd pick. */
  const drawn = async (page, of = '.main') => {
    for (let i = 0; i < 100 && covered(await pixels(page, of)) <= 0.1; i++) await page.waitForTimeout(100);
    assert.ok(covered(await pixels(page, of)) > 0.1, `nothing was drawn in ${of}`);
  };
  const covered = (all) => all.filter((v, i) => i % 4 === 3 && v > 200).length / (all.length / 4);
  const differs = (a, b) => a.reduce((sum, v, i) => sum + Math.abs(v - b[i]), 0) / a.length;
  const middle = async (page) => {
    const { x, y, width, height } = await page.locator('.main').boundingBox();
    return [x + width / 2, y + height / 2];
  };
  const STILL = { reducedMotion: 'reduce' };
  /** Runs before the page's own code, and takes away something a graphics card may not have. */
  const without = (what) => async ({ page }) => page.addInitScript(what);

  look('it moves, changes, and says what you point at', '/paper/#Acme', async (ui) => {
    const { page } = ui;
    await drawn(page);
    const first = await pixels(page);
    assert.equal(await page.locator('#solid').textContent(), '2');
    await page.waitForTimeout(1500);
    assert.ok(differs(first, await pixels(page)) > 0);
    await page.mouse.move(...(await middle(page)));
    await page.waitForFunction(() => /^\d$/.test(document.getElementById('pointed').textContent));
    await page.mouse.click(...(await middle(page)));
    await page.waitForFunction(() => /^\d$/.test(document.getElementById('picked').textContent));
    // the bare page beside it
    const { x, y } = await page.locator('.main').boundingBox();
    await page.mouse.move(x + 3, y + 3);
    await becomes(page, 'pointed', 'null');
    await page.mouse.move(...(await middle(page)));
    await page.mouse.move(5, 5);
    await page.waitForTimeout(300);
    assert.equal(await page.locator('#pointed').textContent(), 'null');
    // sheets come and go
    await ui.button('One more').click();
    await ui.button('Another look').click();
    await page.waitForTimeout(400);
    await ui.button('One less').click();
    await ui.button('One less').click();
    await page.waitForTimeout(1500);
    // one that's hidden, and one that goes while you ask it something
    await ui.button('Hide it').click();
    await page.waitForTimeout(300);
    await ui.button('Hide it').click();
    await drawn(page);
    await ui.button('Pause motion').click();
    const stopped = await pixels(page);
    await page.waitForTimeout(500);
    assert.equal(differs(stopped, await pixels(page)), 0);
    await ui.button('Play motion').click();
    await page.waitForTimeout(1000);
    assert.ok(differs(stopped, await pixels(page)) > 0);
    await ui.button('Take it away').click();
    await page.waitForTimeout(300);
  }, { viewport: { width: 1440, height: 1100 } });

  look('without motion a change is drawn at once', '/paper/#Acme', async (ui) => {
    const { page } = ui;
    await drawn(page);
    const first = await pixels(page);
    await ui.button('Another look').click();
    await page.waitForTimeout(100);
    const second = await pixels(page);
    assert.ok(differs(first, second) > 1);
    await ui.button('One less').click();
    await page.setViewportSize({ width: 800, height: 1100 });
    await drawn(page);
  }, STILL);

  for (const [how, first] of [['WebGL', undefined], ['plain shapes', () => without(WITHOUT.WebGL)]])
    look(`its shadow on the page is softer in the light theme, with ${how}`, '/paper/#Acme', async (ui) => {
      const { page } = ui;
      await drawn(page);
      const shade = (all) => all.filter((v, i) => i % 4 === 3 && v < 200).reduce((sum, v) => sum + v, 0);
      const light = shade(await pixels(page));
      assert.ok(light > 0);
      // nothing moves, so it has to be drawn again because of the theme
      await ui.button('Dark theme').click();
      await page.waitForTimeout(100);
      const dark = shade(await pixels(page));
      assert.ok(dark > light * 1.5, `${light} and ${dark}`);
    }, { ...STILL, colorScheme: 'light', first: (ui) => first?.()(ui) });

  look('a finger points at nothing, and can pick', '/paper/#Acme', async (ui) => {
    const { page } = ui;
    const canvas = page.locator('.main');
    await canvas.scrollIntoViewIfNeeded();
    await canvas.dispatchEvent('pointermove', { pointerType: 'touch' });
    await canvas.dispatchEvent('pointerout', { pointerType: 'touch' });
    await canvas.tap();
    await page.waitForFunction(() => /^\d$/.test(document.getElementById('picked').textContent));
    assert.equal(await page.locator('#pointed').textContent(), 'nothing');
  }, PHONE);

  const WITHOUT = {
    WebGL: () => {
      const get = HTMLCanvasElement.prototype.getContext;
      HTMLCanvasElement.prototype.getContext = function (kind, ...rest) {
        return kind === 'webgl2' ? null : get.call(this, kind, ...rest);
      };
    },
    'float textures': () => {
      WebGL2RenderingContext.prototype.getExtension = () => null;
    },
    'full float textures': () => {
      const get = WebGL2RenderingContext.prototype.getExtension;
      WebGL2RenderingContext.prototype.getExtension = function (name) {
        return /half_float/.test(name) ? get.call(this, 'EXT_color_buffer_float') : null;
      };
    },
    'smooth float textures': () => {
      const get = WebGL2RenderingContext.prototype.getExtension;
      WebGL2RenderingContext.prototype.getExtension = function (name) {
        return /float_linear/.test(name) ? null : get.call(this, name);
      };
    },
    'shaders that link': () => {
      WebGL2RenderingContext.prototype.getProgramParameter = () => false;
    },
    'a buffer to draw in': () => {
      WebGL2RenderingContext.prototype.checkFramebufferStatus = () => 0;
    },
    'an answer in time': () => {
      WebGL2RenderingContext.prototype.clientWaitSync = () => WebGL2RenderingContext.TIMEOUT_EXPIRED;
    },
  };
  for (const [what, init] of Object.entries(WITHOUT))
    look(`it's there without ${what}`, '/paper/#Acme', async ({ page }) => {
      await drawn(page);
      await drawn(page, '.odd');
      const [x, y] = await middle(page);
      const words = () => page.locator('#pointed').textContent();
      await page.mouse.move(x, y);
      await page.waitForTimeout(600);
      // without an answer it can't know which sheet it is
      if (/answer/.test(what)) return assert.equal(await words(), 'null');
      // a busy graphics card may answer too late, and then it's asked again when the mouse moves on
      for (let i = 0; i < 50 && !/^\d$/.test(await words()); i++) {
        await page.mouse.move(x + (i % 2), y);
        await page.waitForTimeout(300);
      }
      assert.match(await words(), /^\d$/);
    }, { ...STILL, viewport: { width: 1440, height: 1100 }, first: without(init) });

  look('a graphics card that goes away', '/paper/#Acme', async (ui) => {
    const { page } = ui;
    await page.waitForFunction(() => window.card);
    await page.evaluate(() => window.card.getExtension('WEBGL_lose_context').loseContext());
    await ui.button('Another look').click();
    await drawn(page);
    await page.mouse.move(...(await middle(page)));
    await page.waitForFunction(() => /^\d$/.test(document.getElementById('pointed').textContent));
  }, {
    ...STILL,
    first: without(() => {
      const get = HTMLCanvasElement.prototype.getContext;
      HTMLCanvasElement.prototype.getContext = function (kind, ...rest) {
        const context = get.call(this, kind, ...rest);
        if (kind === 'webgl2') window.card = context;
        return context;
      };
    }),
  });

  const every = (ms) =>
    without(`requestAnimationFrame = (run) => setTimeout(() => run(performance.now()), ${ms})`);
  look('a slow computer gets a picture that is less work', '/paper/#Acme', async ({ page }) => {
    await page.locator('.main').waitFor();
    // it may have started on that already, so what counts is the size it starts with
    await page.waitForFunction(() => {
      const main = document.querySelector('.main');
      const most = Math.min(devicePixelRatio, 2, 2600 / Math.max(main.clientWidth, main.clientHeight));
      // before it starts, a canvas has a shape of its own
      const fits = Math.abs(main.width / main.height - main.clientWidth / main.clientHeight) < 0.02;
      return fits && main.width < Math.round(main.clientWidth * most) - 1;
      // frames that take very long don't count, so on a busy computer this needs a while
    }, undefined, { timeout: 60000 });
    assert.ok(covered(await pixels(page)) > 0.1);
  }, { first: every(75) });

  look('nothing jumps after a computer was asleep', '/paper/#Acme', async ({ page }) => {
    await drawn(page);
    const before = await pixels(page);
    await page.waitForTimeout(1200);
    assert.equal(differs(before, await pixels(page)), 0);
  }, { first: every(450) });
});

describe('the layout', { concurrency: 6 }, () => {
  const EDITION = '@studio-test/outside';
  atEveryWidth(EDITION, '/pieces/#Acme');
  atEveryWidth(EDITION, '/tall/#Acme@new-pricing');
  atEveryWidth(EDITION, '/paper/#Acme');
  atEveryWidth(EDITION, '/secret/#Globex');
  atEveryWidth(EDITION, '/slow/#Acme@new-pricing', undefined, {
    name: 'a folded menu',
    kept: { 'lotaki-studio-slim': 'slim' },
  });
  atEveryWidth(EDITION, '/pieces/#Acme', async ({ page, button, scope }, note, width) => {
    const small = await button(/^Menu$/).isVisible();
    if (small) await button(/^Menu$/).click();
    await note(`the menu at ${width}`);
    await scope('Tenant').click();
    await note(`the lists of the scope at ${width}`);
    await page.keyboard.press('Escape');
    await button('Go to').click();
    await note(`Go to at ${width}`);
    await page.keyboard.press('Escape');
    if (small) await button(/^Menu$/).click();
    for (const name of [/^Color/, /^Row/]) {
      await button(name).click();
      await note(`${name} at ${width}`);
      await page.keyboard.press('Escape');
    }
    await page.locator('#thing').click({ button: 'right' });
    await note(`the right-click menu at ${width}`);
    await page.keyboard.press('Escape');
  }, { name: 'everything that opens' });
});
