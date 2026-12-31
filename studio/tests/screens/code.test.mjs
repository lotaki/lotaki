// Code in its colours: Rust, DQL, DTL and access rules, and every place that shows one of them.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import '../../scripts/read-edition.mjs';
import { group, screens, settle, still } from './help.mjs';

const { coloured } = await import('../../core/code.ts');

/** The pieces with a colour, as "look text". Together all pieces have to be the text again. */
const looks = (text, language) => {
  const pieces = coloured(text, language);
  assert.equal(pieces.map((p) => p.text).join(''), text);
  return pieces.filter((p) => p.look).map((p) => `${p.look} ${p.text}`);
};

test('a query: its steps, conditions, texts and parameters', () => {
  assert.deepEqual(looks('source ticket\n| where status in ("open", "a\\"b") and topic == $what -- why\n| sort arrived desc', 'dql'), [
    'wo source', 'wo where', 'wo in', 'va "open"', 'va "a\\"b"', 'wo and', 'pa $what', 'no -- why', 'wo sort', 'wo desc',
  ]);
  // a column may be called what a step is called
  assert.deepEqual(looks('source plan | where limit > 5 | limit 2', 'dql'), ['wo source', 'wo where', 'wo limit']);
  assert.deepEqual(looks('source plan | where name == "op', 'dql'), ['wo source', 'wo where', 'va "op']);
});

test('what is between backticks in a query is DTL', () => {
  assert.deepEqual(looks('source plan | compute k = `if price then "a" else null` | limit 2', 'dql'), [
    'wo source', 'wo compute', 'wo if', 'wo then', 'va "a"', 'wo else', 'wo null', 'wo limit',
  ]);
  assert.deepEqual(looks('source plan | where `not price', 'dql'), ['wo source', 'wo where', 'wo not']);
});

test('DTL: comments in comments, values in texts, types, and keys that look like words', () => {
  assert.deepEqual(looks('-- days\nfn waited(since: datetime, most: int = 60) -> string:\n  "for {plural(days, "day")} now"', 'dtl'), [
    'no -- days', 'wo fn', 'pa datetime', 'pa int', 'pa string', 'va "for {plural(days, "day")} now"',
  ]);
  assert.deepEqual(looks('{- one {- two -} -} true', 'dtl'), ['no {- one {- two -} -}', 'wo true']);
  assert.deepEqual(looks('{if: 1, true : 2}', 'dtl'), []);
  assert.deepEqual(looks('if a.type:\n  1\nelse: 2', 'dtl'), ['wo if', 'wo else']);
  assert.deepEqual(looks('try:\n  andy', 'dtl'), ['wo try']);
});

test('access rules have words of their own around DTL', () => {
  assert.deepEqual(looks('allow read when can(read)\nrequire purpose == "support" // why', 'rules'), [
    'wo allow', 'wo when', 'wo require', 'va "support"', 'no // why',
  ]);
  assert.deepEqual(looks('allow read when limit > 2 or can(limit)', 'rules'), ['wo allow', 'wo when', 'wo or']);
});

test('Rust: attributes, types, words, texts and single characters', () => {
  assert.deepEqual(looks('#[derive(Table)]\npub struct Plan {\n    seats: i64, // paid\n}', 'rust'), [
    'wo #[derive(Table)]', 'wo pub', 'wo struct', 'pa Plan', 'pa i64', 'no // paid',
  ]);
  assert.deepEqual(looks('let a = f("one\\"\n two", \'"\', r#"a "b""#).await?; /* z', 'rust'), [
    'wo let', 'va "one\\"\n two"', "va '\"'", 'va r#"a "b""#', 'wo await', 'no /* z',
  ]);
});

test('odd texts lose nothing and take no time', () => {
  for (const language of ['rust', 'dql', 'dtl', 'rules']) {
    assert.deepEqual(coloured('', language), []);
    for (const odd of ['{', '{-', '"', '"{', '`', '\\"', '--', ' ', '\n', '/*', 'a:', "'\\", '🙂'])
      looks(odd.repeat(300), language);
  }
});

/* ---------- on screen ---------- */

const screen = screens();
/** The pieces with a colour in there, as "look text", if each has the colour that goes with it. */
const shown = (place) =>
  place.evaluate((box) => {
    const names = { no: '--mute', wo: '--water', va: '--sand', pa: '--plum' };
    // inside of Studio, because its colours only have names in there
    const probe = document.querySelector('.studio').appendChild(document.createElement('i'));
    const colourOf = (name) => {
      probe.style.color = `var(${name})`;
      return getComputedStyle(probe).color;
    };
    const wrong = [];
    const found = [...box.querySelectorAll(Object.keys(names).map((n) => `span.${n}`).join())].map((e) => {
      if (getComputedStyle(e).color !== colourOf(names[e.className])) wrong.push(e.textContent);
      return `${e.className} ${e.textContent}`;
    });
    probe.remove();
    return wrong.length ? { wrong } : found;
  });
const has = (found, ...all) => Array.isArray(found) && all.every((one) => found.includes(one));

for (const colorScheme of ['dark', 'light']) {
  const how = { ...still, colorScheme };

  screen(`queries have colours, ${colorScheme}`, async ({ open, ok }) => {
    const page = await open('queries/open_tickets', how);
    const text = await shown(page.locator('.qet'));
    ok('where you write one', has(text, 'wo source', 'wo where', 'va "open"', 'wo desc'), text);
    await page.getByLabel('The query').press('Control+Enter');
    await settle(page, 60);
    await page.locator('.pnh .vws').getByRole('button', { name: /^Runs/ }).click();
    const run = await shown(page.locator('.qrn code').first());
    ok('and in the times you ran it', has(run, 'wo source', 'wo where', 'va "open"'), run);
    ok('on one line', (await page.locator('.qrn code').first().evaluate((e) => e.getClientRects().length && e.offsetHeight)) < 30);
  });

  screen(`the schema has colours, ${colorScheme}`, async ({ open, ok }) => {
    const page = await open('schema/ticket', how);
    const rust = await shown(page.locator('.sco'));
    ok('the table in Rust', has(rust, 'wo #[derive(Table)]', 'wo struct', 'pa Ticket', 'pa String'), rust);
    await page.locator('.sfc .vws').getByRole('button', { name: 'Who may do what' }).click();
    const rules = await shown(page.locator('.srl'));
    ok('who may do what', has(rules, 'wo allow', 'wo when'), rules);
  });

  screen(`an agent in Rust has colours, ${colorScheme}`, async ({ open, ok }) => {
    const page = await open('agents/triage/purpose', how);
    await page.getByRole('button', { name: 'Rust', exact: true }).click();
    const code = group(page, 'The agent in Rust');
    await code.getByText('Agent', { exact: true }).waitFor();
    const rust = await shown(code);
    ok('its words, types and texts', has(rust, 'wo let', 'pa Agent', 'va "triage"', 'wo await'), rust);
    const lines = await code.evaluate((e) => e.innerText.split('\n').slice(0, 2));
    ok('a piece is no line of its own', /^let \w+ = Agent::new\("triage"\)$/.test(lines[0]), lines);
  });

  screen(`a filter as a query has colours, ${colorScheme}`, async ({ open, ok }) => {
    const page = await open('tables/ticket', how);
    await page.locator('.ftp summary').click();
    const query = await shown(page.locator('.fdq pre'));
    ok('in the panel', has(query, 'wo source'), query);
  });
}
