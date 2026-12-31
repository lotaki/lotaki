/*
 * Tests Studio-matching syntax highlighting across all languages shown on the Lotaki site.
 * Run: node tests/code.mjs
 */
import assert from 'node:assert/strict';
import { coloured } from '../components/site/code.ts';

const samples = [
  {
    lang: 'rust',
    code: '#[tokio::test]\nasync fn demo() {\n    let db = lotaki::open("./data").await?;\n    // ok\n    let id: Id<Ticket> = Id::new();\n}',
    expect: [
      ['#[tokio::test]', 'wo'],
      ['async', 'wo'],
      ['fn', 'wo'],
      ['let', 'wo'],
      ['"./data"', 'va'],
      ['// ok', 'no'],
      ['Id', 'pa'],
      ['Ticket', 'pa'],
    ],
  },
  {
    lang: 'ts',
    code: 'import { action } from "@lotaki/server";\n// save\nexport const finish = action({\n  run: async (tx, id: Id<"task">) => true,\n});',
    expect: [
      ['import', 'wo'],
      ['"@lotaki/server"', 'va'],
      ['// save', 'no'],
      ['export', 'wo'],
      ['const', 'wo'],
      ['async', 'wo'],
      ['Id', 'pa'],
      ['true', 'wo'],
    ],
  },
  {
    lang: 'python',
    code: 'from lotaki import action\n# run\n@action(writes={Task: ["status"]})\nasync def finish(tx, id: Id[Task]) -> bool:\n    return True',
    expect: [
      ['from', 'wo'],
      ['import', 'wo'],
      ['# run', 'no'],
      ['@action', 'wo'],
      ['Task', 'pa'],
      ['"status"', 'va'],
      ['async', 'wo'],
      ['def', 'wo'],
      ['bool', 'pa'],
      ['return', 'wo'],
      ['True', 'wo'],
    ],
  },
  {
    lang: 'dql',
    code: 'source invoice\n| asOf $quarter_end\n| where `balance > 0`\n| match text for "refund" -- comment\n| limit 10',
    expect: [
      ['source', 'wo'],
      ['asOf', 'wo'],
      ['$quarter_end', 'pa'],
      ['where', 'wo'],
      ['match', 'wo'],
      ['for', 'wo'],
      ['"refund"', 'va'],
      ['-- comment', 'no'],
      ['limit', 'wo'],
    ],
  },
  {
    lang: 'sql',
    code: "SELECT t.*, c.name AS customer\nFROM ticket t\nLEFT JOIN customer c ON c.id = t.customer_id\nWHERE t.status = 'open'\nLIMIT 8;",
    expect: [
      ['SELECT', 'wo'],
      ['AS', 'wo'],
      ['FROM', 'wo'],
      ['LEFT', 'wo'],
      ['JOIN', 'wo'],
      ['WHERE', 'wo'],
      ["'open'", 'va'],
      ['LIMIT', 'wo'],
    ],
  },
  {
    lang: 'rules',
    code: '// access\ntable payment {\n  limit 200 different patient\n  allow read\n    when user.team == team\n  require set status "paid"\n    approved by 2\n    when amount > 10000\n}',
    expect: [
      ['// access', 'no'],
      ['table', 'wo'],
      ['limit', 'wo'],
      ['200', 'va'],
      ['different', 'wo'],
      ['allow', 'wo'],
      ['when', 'wo'],
      ['require', 'wo'],
      ['"paid"', 'va'],
      ['approved', 'wo'],
      ['by', 'wo'],
      ['2', 'va'],
      ['10000', 'va'],
    ],
  },
  {
    lang: 'toml',
    code: 'profile = "agents"\nmemory = "8GB"\n# dev\nnpx lotaki dev',
    expect: [
      ['"agents"', 'va'],
      ['"8GB"', 'va'],
      ['# dev', 'no'],
    ],
  },
];

for (const { lang, code, expect } of samples) {
  const pieces = coloured(code, lang);
  assert.equal(
    pieces.map((p) => p.text).join(''),
    code,
    `${lang}: round-trip text must match input exactly`,
  );
  for (const [token, look] of expect) {
    assert.ok(
      pieces.some((p) => p.text === token && p.look === look),
      `${lang}: expected "${token}" to have look "${look}", got ${JSON.stringify(pieces.filter((p) => p.text.includes(token)))}`,
    );
  }
}

console.log(`code highlighting checks passed (${samples.length} languages)`);
