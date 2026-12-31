/*
 * Nothing in here is written twice. When this fails, move what both places have to one that they share:
 * core/ for what any screen could use, and a plugin's share/ or pieces/ for what belongs to it.
 */
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { test } from 'node:test';
import { ROOT } from '../../scripts/read-edition.mjs';

/** This many words and signs in a row are no accident. It's about six lines. */
const RUN = 45;
/** Three lines of style, such as a flex box with a gap, often are. */
const LINES = 4;

const filesIn = (ending) =>
  ['app', 'core', 'plugins', 'connections', 'editions'].flatMap((folder) =>
    readdirSync(path.join(ROOT, folder), { recursive: true })
      .filter((f) => ending.test(f))
      .map((f) => ({ name: `${folder}/${f}`, text: readFileSync(path.join(ROOT, folder, f), 'utf8') })),
  );
/** The text without some parts of it, and every line still where it was. */
const without = (text, part) => text.replace(part, (all) => all.replace(/[^\n]/g, ''));

const TOKEN =
  /\/\*[^]*?\*\/|\/\/[^\n]*|`(?:\\.|[^`\\])*`|'(?:\\.|[^'\\\n])*'|"[^"\n]*"|[A-Za-z_$][\w$]*|\d[\w.]*|=>|[!=]==|&&|\|\||\?[?.]|\S/g;
/** Code that's in two places. Imports look the same everywhere, and comments aren't code. */
function repeatedCode(files) {
  const first = new Map();
  const found = [];
  for (const { name, text } of files) {
    const code = without(text, /^import[^]*?;\n/gm);
    let line = 1;
    let read = 0;
    const tokens = [...code.matchAll(TOKEN)].flatMap(({ 0: word, index }) => {
      line += code.slice(read, index).split('\n').length - 1;
      read = index;
      return /^\/[/*]/.test(word) ? [] : [{ word, line }];
    });
    for (let i = 0, last = -2; i + RUN <= tokens.length; i++) {
      const run = tokens.slice(i, i + RUN).map((t) => t.word).join(' ');
      const before = first.get(run);
      if (!before) first.set(run, { name, i, line: tokens[i].line });
      else if (before.name !== name || i - before.i >= RUN) {
        // a long one is still one
        if (i - last > 1) found.push(`${name}:${tokens[i].line} is ${before.name}:${before.line} again`);
        last = i;
      }
    }
  }
  return found;
}

/** Rules with the same lines in them. One inside @media can't be joined with one outside, so those are left out. */
function repeatedStyles(files) {
  const first = new Map();
  const found = [];
  for (const { name, text } of files) {
    const open = [];
    let line = 1;
    for (const [part] of without(text, /\/\*[^]*?\*\//g).matchAll(/[^{};]*[{};]/g)) {
      const words = part.slice(0, -1).trim().replace(/\s+/g, ' ');
      const at = line + part.match(/^\s*/)[0].split('\n').length - 1;
      line += part.split('\n').length - 1;
      if (part.endsWith('{')) open.push({ words, at, lines: [] });
      else if (words) open.at(-1)?.lines.push(words);
      if (!part.endsWith('}')) continue;
      const rule = open.pop();
      if (rule.lines.length < LINES || [...open, rule].some((r) => r.words.startsWith('@'))) continue;
      const body = rule.lines.toSorted().join('; ');
      const here = `${name}:${rule.at} ${rule.words}`;
      if (first.has(body)) found.push(`${here} is ${first.get(body)} again`);
      else first.set(body, here);
    }
  }
  return found;
}

test('no code is written twice', () => {
  assert.deepEqual(repeatedCode(filesIn(/\.tsx?$/)), []);
});

test('no style is written twice', () => {
  assert.deepEqual(repeatedStyles(filesIn(/\.css$/)), []);
});

test('it sees a copy when there is one', () => {
  const lines = Array.from({ length: 12 }, (_, i) => `const a${i} = b(${i});`).join('\n');
  const one = { name: 'one.ts', text: `import { b } from 'b';\n/* first */\n${lines}` };
  const two = { name: 'two.ts', text: `const other = 1;\n// a comment\n${lines}` };
  assert.deepEqual(repeatedCode([one]), []);
  assert.deepEqual(repeatedCode([one, two]), ['two.ts:3 is one.ts:3 again']);
  // twice in one file counts too
  assert.equal(repeatedCode([{ name: 'one.ts', text: `${lines}\nlet x;\n${lines}` }]).length, 1);

  const rule = (name) => `  .${name} {\n    top: 0;\n    left: 0;\n    color: red;\n    margin: 0;\n  }\n`;
  const a = { name: 'a.css', text: `/* a */\n[data-plugin='a'] {\n${rule('x')}}\n` };
  const b = { name: 'b.css', text: `[data-plugin='b'] {\n${rule('y')}}\n` };
  assert.deepEqual(repeatedStyles([a]), []);
  assert.deepEqual(repeatedStyles([a, b]), ['b.css:2 .y is a.css:3 .x again']);
  const inside = { name: 'c.css', text: `@media print {\n${rule('z')}}\n` };
  assert.deepEqual(repeatedStyles([a, inside]), []);
});
