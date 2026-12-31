// The part of DTL that Studio reads and the example runs. Lotaki's own cases say what's right, and the rest
// is about what you see: mistakes, what could come next, the colours, and what gets saved.
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { test } from 'node:test';
import { ROOT } from '../lib.mjs';
// this teaches Node to read Studio's files
import '../../scripts/read-edition.mjs';

const { BUILT_IN, callFor, FAMILIES, knownWith, read, readCall, reader, signatureOf, suggest } = await import(
  '../../plugins/functions/share/index.ts'
);
const { checkOf, Later, outcomeOf, RUNS, shown, Stopped, valueOf } = await import('../../connections/example/run-function.ts');
const { exampleConnection } = await import('../../connections/example/index.ts');

const CASES = path.join(ROOT, '../docs/spec/cases/dtl');
const NOW = Date.UTC(2026, 11, 29, 18);
const none = knownWith([]);
const quote = JSON.stringify;

/* ---------- Lotaki's own cases ---------- */

/** Where the example does something else on purpose. Everything else has to be the same. */
const APART = {
  'functions.json form 17': 'dtl.md proposes to refuse a parameter that is there twice',
  'functions.json host_function_full_name': 'there are no namespaces of your own here',
  'functions.json host_function_other_namespace': 'there are no namespaces of your own here',
  'limits.json call depth default ok': 'the example stops at 500 calls, and Lotaki at 1,000',
  'limits.json call depth set over': 'the case sets a limit of its own',
  'limits.json time': 'the example counts steps and no time',
  'limits.json list over concat': 'the example runs out of steps before the list is too long',
};

/** A value in the cases' JSON as one of the example's own. */
const valueIn = (v) => {
  if (v === null || ['boolean', 'string'].includes(typeof v)) return v;
  if (typeof v === 'number') return Number.isInteger(v) ? BigInt(v) : v;
  if (Array.isArray(v)) return v.map(valueIn);
  if ('$float' in v) return Number(v.$float.replace('Inf', 'Infinity'));
  if ('$int' in v) return BigInt(v.$int);
  if ('$datetime' in v) return valueOf(readCall(`as_datetime("${v.$datetime}")`, none).value, new Map(), 0);
  if ('$function' in v) return { lambda: {} };
  return new Map(Object.entries(v).map(([k, x]) => [k, valueIn(x)]));
};
const isEqual = (a, wanted, close) => {
  const b = valueIn(wanted);
  if (close && typeof a === 'number' && !Number.isNaN(a)) return Math.abs(a - Number(b)) <= close * Math.max(1, Math.abs(a));
  return shown(a) === shown(b) && typeof a === typeof b;
};
/** What a case gives: a value, the kind of error, or that Studio can't do this yet. */
function outcomeIn({ source, call, functions = {}, input }) {
  let node;
  let scope;
  const yours = new Map();
  if (call) {
    const others = Object.entries(functions).map(([name, text]) => ({ name, text }));
    const known = knownWith(others);
    const { value, mistake } = read(source, known);
    if (mistake) return { mistake };
    for (const { text } of others) {
      const { fn } = read(text, known).value;
      yours.set(fn.name, fn);
    }
    const { name, params } = value.fn;
    yours.set(name, value.fn);
    const isNamed = input && !Array.isArray(input);
    const given = isNamed
      ? params.slice(0, params.findLastIndex((p) => p.name in input) + 1).map((p) => input[p.name] ?? null)
      : (input ?? []);
    const place = { at: 0, length: 0 };
    node = { kind: 'call', name, ...place, args: given.map((_, i) => ({ kind: 'name', name: ` ${i}`, ...place })) };
    scope = given.map((v, i) => [` ${i}`, valueIn(v)]);
  } else {
    const { value, mistake } = readCall(source, none, Object.keys(input ?? {}));
    if (mistake) return { mistake };
    node = value;
    scope = Object.entries(input ?? {}).map(([k, v]) => [k, valueIn(v)]);
  }
  try {
    return { value: valueOf(node, yours, NOW, new Map(scope)) };
  } catch (e) {
    if (e instanceof Later) return { later: true };
    if (e instanceof Stopped) return { stopped: e.kind };
    throw e;
  }
}

const seen = { value: 0, stopped: 0, mistake: 0 };
for (const file of readdirSync(CASES).filter((f) => !['access_rules.json', 'schema.json'].includes(f)))
  test(`Lotaki's cases in ${file}`, () => {
    const wrong = [];
    for (const one of JSON.parse(readFileSync(path.join(CASES, file))).cases) {
      const wanted = one.rust ?? one.go;
      const name = `${file} ${one.name}`;
      if (!wanted) continue;
      const got = outcomeIn(one);
      if (got.later || got.mistake?.later || wanted.unstable) continue;
      const isRight = got.mistake
        ? !!wanted.error
        : got.stopped
          ? wanted.error?.kind === got.stopped
          : !wanted.error && isEqual(got.value, wanted.value, one.close);
      if (isRight) for (const kind in seen) seen[kind] += +(kind in got);
      // one that's right after all has to leave the list
      if (isRight === name in APART)
        wrong.push(`${name}: ${one.source} gave ${got.mistake?.message ?? got.stopped ?? shown(got.value)}, not ${quote(wanted)}`);
    }
    assert.deepEqual(wrong, []);
  });
test('that was a good part of them', () => {
  assert.ok(seen.value > 2000 && seen.stopped > 900 && seen.mistake > 600, quote(seen));
});

/* ---------- what comes with DTL ---------- */

const outcome = (call, yours = []) => {
  const known = knownWith(yours);
  const { value, mistake } = readCall(call, known);
  if (mistake) return { why: mistake.message, kind: 'mistake' };
  return outcomeOf(value, new Map(yours.map(({ text }) => read(text, known).value.fn).map((fn) => [fn.name, fn])), NOW);
};
const gives = (call, yours) => outcome(call, yours).value ?? outcome(call, yours).why;

test('every function that comes with DTL is in the list once, and its example is right', () => {
  const all = FAMILIES.flatMap((f) => f.functions);
  assert.equal(all.length, 224);
  assert.equal(BUILT_IN.size, 224);
  const names = all.flatMap(({ name, also = [] }) => [name, ...also]);
  assert.equal(new Set(names).size, names.length);
  const wrong = [];
  let ran = 0;
  for (const { name, signature, about, example, mark } of all) {
    if (!about || !signature.startsWith(`${name}(`)) wrong.push(`${name} says too little`);
    if (!example) {
      if (!mark) wrong.push(`${name} has no example`);
      continue;
    }
    const [call, answer] = example.map((text) => readCall(text, none));
    if (call.mistake || answer.mistake) wrong.push(`${name}: ${quote(call.mistake ?? answer.mistake)}`);
    else if (RUNS.has(name) && ++ran && !checkOf(call.value, answer.value, new Map(), NOW).right) wrong.push(`${name}: ${example}, not ${gives(example[0])}`);
  }
  assert.deepEqual(wrong, []);
  assert.ok(ran > 55, ran);
});

/** The rows of its tables: how it's called, its other names, what it does, for nothing, its errors, and its mark. */
const rows = readFileSync(path.join(ROOT, '../docs/spec/dtl.md'), 'utf8')
  .split('\n')
  .filter((l) => /^\| `[\w:]+\(/.test(l))
  .map((l) => l.slice(2, -2).split(/(?<!\\) \| ?/).map((cell) => cell.trim().replaceAll('\\|', '|')))
  .filter((cells) => cells.length === 6);
/** What stands between backticks. */
const code = (cell) => [...cell.matchAll(/(error )?`([^`]*)`/g)].map(([, error = '', text]) => error + text);
/** Said shorter or more plainly than there, or it's about what Lotaki does and Go doesn't. */
const REWORDED = 'as_bool dt_add dt_format format_percent hash::md5 hash::sha1 pad_left pad_right random seq sort sort_by start_of stdev to_string variance'.split(' ');
test('the reference says what the specification says', () => {
  assert.equal(rows.length, 224);
  const wrong = [];
  const differ = [];
  for (const [call, also, about, empty, errors, mark] of rows) {
    const [signature] = code(call);
    const fn = BUILT_IN.get(signature.split('(')[0]);
    const should = {
      signature,
      also: code(also),
      empty: /^Takes nothing|counts as 0/.test(empty) ? [] : code(empty),
      errors: code(errors),
      mark: mark === 'Stable' ? '' : mark.toLowerCase(),
    };
    const is = { signature: fn.signature, also: fn.also ?? [], empty: fn.empty ?? [], errors: fn.errors ?? [], mark: fn.mark ?? '' };
    if (quote(is) !== quote(should)) wrong.push(`${fn.name}: ${quote(is)}, not ${quote(should)}`);
    if (fn.about !== about.replace(/`|\*\*/g, '').replace(/\.$/, '')) differ.push(fn.name);
  }
  assert.deepEqual(wrong, []);
  assert.deepEqual(differ.sort(), REWORDED);
  assert.match(BUILT_IN.get('seq').about, /10 million entries is an error/);
});
test('what it warns about is so', () => {
  const warned = [...BUILT_IN.values()].filter((f) => f.warn).map((f) => f.name).sort();
  assert.deepEqual(warned, 'as_bool business_days_between dt_add dt_subtract format_percent hash::md5 hash::sha1 pad_left pad_right random start_of stdev variance'.split(' '));
  assert.match(BUILT_IN.get('random').warn, /can guess what comes next, so don't make a secret with it/);
  for (const [call, wanted] of [
    ['as_bool("false")', 'true'],
    ['dt_add("2026-01-31", 1, "month")', 'as_datetime("2026-03-03T00:00:00Z")'],
    ['dt_subtract("2026-03-31", 1, "month")', 'as_datetime("2026-03-03T00:00:00Z")'],
    ['start_of("2026-12-30", "week") | day_of_week', '0'],
  ])
    assert.equal(gives(call), wanted, call);
});

test('what the cases leave out', () => {
  for (const [call, wanted] of [
    ['now()', 'as_datetime("2026-12-29T18:00:00Z")'],
    ['today()', 'as_datetime("2026-12-29T00:00:00Z")'],
    ['random() < 1', 'true'],
    ['random_int(4, 4)', '4'],
    ['random_int(1, 6) in range(1, 7)', 'true'],
    ['as_datetime("2026-03-15T10:00:00+05:30")', 'as_datetime("2026-03-15T10:00:00+05:30")'],
    ['as_datetime("2026-03-15T10:00:00.25-08:00")', 'as_datetime("2026-03-15T10:00:00.25-08:00")'],
    ['"{as_datetime("2026-03-15T10:00:00+05:30")}"', '"2026-03-15 10:00:00 +0530 +0530"'],
    ['{"a b": "{len("x")}", c: [1.0, null]}', '{"a b": "1", c: [1.0, null]}'],
    ['"\\{"', '"\\{"'],
    ['x => x', 'a lambda'],
    ['as_float("inf")', 'as_float("+Inf")'],
    ['shout(1)', "There's no function called shout."],
    ['[1, 2] == [1, 2, 3]', 'false'],
    ['"ab" < "a"', 'false'],
    ['"{[0.0, -0.0]}"', '"[0 -0]"'],
    ['start_of("2026-03-15", "month")', 'as_datetime("2026-03-01T00:00:00Z")'],
    ['let a = range(0, 25) in a | map(x => "0123456789") | join("") | len', '250'],
    ['abs(3) + as_int(5)', '8'],
    ['let small = 1 < 2 in small', 'true'],
    ['as_datetime("2026-03-15T10:30Z") | hour', '10'],
    [`range(0, 180000) | map(x => "${'0123456789'.repeat(10)}") | join("")`, 'That text is longer than 16 MiB.'],
    ['abs(-9223372036854775807 - 1)', '9223372036854775808.0'],
    ['sort_by([{a: 2}, 1, {a: 1}, {}], "a")', '[{a: 1}, {a: 2}, 1, {}]'],
    // not a number, and not a zero either
    ['1 / as_float("nan")', 'as_float("NaN")'],
    ['5 % as_float("nan")', 'as_float("NaN")'],
    ['1 / 0.0', "You can't divide by zero."],
    // the years there are
    ['dt_add("2026-01-01", 1000000, "year")', 'A moment is somewhere in the years 1 to 9999.'],
    ['dt_subtract("2026-01-01", 1000000, "year")', 'A moment is somewhere in the years 1 to 9999.'],
    ['dt_add("2026-01-01", 200000000, "day")', 'A moment is somewhere in the years 1 to 9999.'],
    ['as_datetime("0000-01-01")', 'A moment is somewhere in the years 1 to 9999.'],
    ['as_datetime("0001-01-01") | dt_subtract(1, "day")', 'A moment is somewhere in the years 1 to 9999.'],
    ['as_datetime("0001-01-01")', 'as_datetime("0001-01-01T00:00:00Z")'],
    ['dt_add("9999-12-31", 1, "day")', 'A moment is somewhere in the years 1 to 9999.'],
    ['dt_add("2026-03-15T23:30:00+05:30", 2, "hour")', 'as_datetime("2026-03-16T01:30:00+05:30")'],
    ['as_datetime("2026-03-15T10:00:00+24:00") | is_null', '"2026-03-15T10:00:00+24:00" isn\'t a moment. Write it like "2026-12-29" or "2026-12-29T18:00:00Z".'],
    ['as_datetime("2026-03-15T10:00:00+10:60") | is_null', '"2026-03-15T10:00:00+10:60" isn\'t a moment. Write it like "2026-12-29" or "2026-12-29T18:00:00Z".'],
    ['day("jan 2, 2026") + month("05-MAR-2026")', '5'],
    // words every object has in a browser are no units
    ['diff("2026-01-01", "2026-01-02", "constructor")', 'There\'s no unit called "constructor".'],
    ['dt_add("2026-01-01", 1, "constructor")', 'There\'s no unit called "constructor".'],
    ['start_of("2026-01-01", "constructor")', 'There\'s no unit called "constructor".'],
    ['max(false, null)', 'false'],
    ['min([true, 5])', 'true'],
    ['round(7, 100)', '7.0'],
    ['round(0.1, 200)', '0.1'],
    ['round(1250, -2)', '1300.0'],
    ['upper("ᾳᾀᾧῃß")', '"ᾼᾈᾯῌß"'],
    ['as_float("-nan")', '"-nan" isn\'t a number.'],
    ['as_float("NaN") | is_number', 'false'],
    ['as_float("0x.8p1") + as_float("-inf")', 'as_float("-Inf")'],
    ['as_float("0x.8p1")', '1.0'],
    // each kind of value once, the first one of those that are the same
    ['unique([1, 1.0, "1", true, true, null, null, 1.5, 1.5, as_float("nan"), as_float("nan")])', '[1, "1", true, null, 1.5, as_float("NaN")]'],
    ['unique([[1, 2], [1.0, 2], [2, 1], {a: 1, b: 2}, {b: 2, a: 1}, {a: "1"}])', '[[1, 2], [2, 1], {a: 1, b: 2}, {a: "1"}]'],
    ['unique([as_datetime("2026-01-01T01:00:00+01:00"), as_datetime("2026-01-01")]) | len', '1'],
    ['unique([x => x, x => x]) | len', '2'],
    // as they are, because DTL has no way to write them
    ['"\u0001{"\b"}"', '"\u0001\b"'],
    ['"a\\tb\\n\\r\\"\\\\"', '"a\\tb\\n\\r\\"\\\\"'],
  ])
    assert.equal(gives(call), wanted, call);
  assert.equal(outcome('upper(').kind, 'mistake');
  assert.deepEqual(outcome('1 + 1'), { value: '2', type: 'int' });
  assert.equal(outcome('x => x').type, 'unknown');
  const later = outcome('json::parse("1")');
  assert.deepEqual(later, { why: "This example can't run json::parse. It's part of DTL, so Lotaki will.", kind: 'later' });
  assert.equal(outcome('1 / 0').kind, 'stopped');
});

test('what goes wrong in Studio itself is no mistake of yours', () => {
  const broken = { kind: 'nothing' };
  assert.throws(() => outcomeOf(broken, new Map(), NOW), TypeError);
  assert.throws(() => readCall(null, none), TypeError);
});

test('what would hold up the page is stopped', () => {
  const long = 'let a = "0123456789" in let b = a ++ a ++ a ++ a ++ a ++ a ++ a ++ a in let c = b ++ b ++ b ++ b ++ b ++ b ++ b ++ b in let d = c ++ c ++ c ++ c ++ c ++ c ++ c ++ c in let e = d ++ d ++ d ++ d ++ d ++ d ++ d ++ d in ';
  const start = performance.now();
  assert.equal(gives('unique(range(0, 30000)) | len'), '30000');
  for (const call of [
    `${long} range(0, 100000) | map(x => upper(e)) | len`,
    `${long} range(0, 100000) | map(x => e < e) | len`,
    'let a = range(0, 100000) in range(0, 100000) | map(x => a == a) | len',
    'let a = range(0, 100000) in range(0, 100000) | map(x => sum(a)) | len',
    'let a = range(0, 100000) in range(0, 100000) | map(x => "{a}") | len',
    'range(0, 600000)',
  ])
    assert.match(gives(call), /more than a million steps/, call);
  // a quiet computer takes one second for all of it, and without the steps it's hours
  assert.ok(performance.now() - start < 60_000, performance.now() - start);
});

test('a test is right when both sides are equal, or written the same', () => {
  const check = (call, wanted) => checkOf(readCall(call, none).value, readCall(wanted, none).value, new Map(), NOW);
  assert.deepEqual(check('1 + 1', '2.0'), { right: true, gave: { value: '2', type: 'int' } });
  assert.equal(check('as_float("nan")', 'as_float("nan")').right, true);
  assert.deepEqual(check('1 + 1', '3'), { right: false, gave: { value: '2', type: 'int' } });
  assert.equal(check('1 / 0', '3').gave.kind, 'stopped');
  assert.equal(check('1', '1 / 0').right, false);
});

test('one that calls itself for ever is stopped', () => {
  // a lambda only can with the name of a function that comes with DTL
  assert.match(gives('let abs = (n => abs(n + 1)) in abs(1)'), /more than 500 deep/);
  // a large one fills the room before that
  const large = `${'['.repeat(120)}abs(n)${']'.repeat(120)}`;
  assert.match(gives(`let abs = (n => ${large}) in abs(1)`), /too deep in itself/);
  // one of yours can't, and two of them can't by way of each other
  assert.match(mistakeIn(f('f(a)')).message, /can't call itself/);
  assert.match(mistakeIn(f('g(a)'), [{ name: 'g', text: f('f(a)', 'fn g(a: int) -> any') }]).message, /g already calls f/);
});

/* ---------- mistakes ---------- */

const f = (body, head = 'fn f(a: int) -> any') => `${head}:\n  ${body}`;
/** The mistake in a function, and the part of the text it's about. */
const mistakeIn = (text, yours = []) => {
  const { mistake } = read(text, knownWith([...yours, { name: 'f', text }]));
  return mistake && { ...mistake, of: text.slice(mistake.at, mistake.at + mistake.length) };
};
test('a mistake says what it is, where it is and what to do', () => {
  const twice = mistakeIn(f('let a = 1\n  a'));
  assert.equal(twice.of, 'a');
  assert.equal(twice.message, "There's already something called a.");
  assert.ok(twice.hint);
  const typo = mistakeIn(f('uper("a")'));
  assert.equal(typo.of, 'uper');
  assert.match(typo.hint, /Did you mean "upper"\?/);
  for (const text of [f("'a'"), f('a & 1'), f('upper()'), f('upper(1, 2, 3)'), f('b'), f('"a'), f('"a\n  "'), f('"{a'), f('"{a\n  }"'), f('#'), f('1 < 2 < 3'), f('let global = 1 in 2'), 'fn f(a: int) -> int a',  '', 'fn', 'let a = 1'])
    assert.ok(mistakeIn(text)?.message, text);
  assert.equal(mistakeIn(f('a')), undefined);
  // a whole character, and not half of it
  const smile = mistakeIn(f('a + 😀'));
  assert.deepEqual([smile.message, smile.of], ['DTL has no 😀 here.', '😀']);
  assert.match(mistakeIn('fn f(a: int, a: int) -> int:\n  a').message, /already something called a\./);
  assert.match(mistakeIn('fn f(global: int) -> int:\n  1').message, /already something called global\./);
  for (const body of ['"a" + -2', '-a + "b"']) assert.match(mistakeIn(f(body)).message, /a text and the other a number/, body);
  assert.equal(mistakeIn(f('-a')), undefined);
  // it does nothing yet, however many empty lines it has
  for (const end of ['', '\n', '\n\t', '\n  \n\n']) assert.equal(mistakeIn(`fn f() -> int:${end}`), undefined, quote(end));
  assert.match(mistakeIn('fn f(a: int) -> int:\n  let b = [\n    a\n    ]\n  b').message, /ended before this line/);
  // two letters off is a typo, and three aren't
  assert.match(mistakeIn(f('trnucate("a", 1)')).hint, /"truncate"/);
  assert.equal(mistakeIn(f('trnuctae("a", 1)')).hint, undefined);
});
test('one that goes on and on is a mistake, and nothing breaks', () => {
  for (const [part, most] of [[' | abs', 255], ['?.a', 255], ['.a', 255], ['?.[0]', 255], ['[0]', 255]]) {
    assert.equal(mistakeIn(f(`a${part.repeat(most)}`)), undefined, part);
    for (const n of [most + 1, 20_000]) {
      const { message, at } = mistakeIn(f(`a${part.repeat(n)}`));
      assert.equal(message, 'These are too many in a row.', part);
      assert.ok(at > 0);
    }
  }
  assert.match(readCall(`1${' | abs'.repeat(4000)}`, none).mistake.message, /too many in a row/);
  // rows in rows: each is short enough, and together they're too deep for the browser
  let rows = '1';
  for (let i = 0; i < 200; i++) rows = `(${rows}${' + 1'.repeat(250)})`;
  const deep = mistakeIn(f(rows));
  assert.equal(deep.message, 'This is too deep in itself for this example.');
});
test('names that every object has are names like any other', async () => {
  const text = 'fn constructor(a: toString) -> int:\n  1';
  const { value } = read(text, none);
  assert.equal(value.signature, 'constructor(a: toString) -> int');
  assert.equal(callFor(value.fn), 'constructor(null)');
  const functions = service();
  await functions.save({ name: '', text, tests: [] });
  assert.equal((await functions.run('constructor(null)')).value, '1');
  assert.equal(mistakeIn('\n-- why\n\nfn f(a: int) -> int\n=> a'), undefined);
});
test('what this example leaves for later says so', () => {
  for (const body of ['match a:\n    1 => 2', 'raise "no"', 'try a catch 1', '[...a]', 'for x in a: x', 'fn (x) => x'])
    assert.equal(mistakeIn(f(body))?.later, true, body);
});

test('what a text says about itself', () => {
  const text = `-- What it's\n--- for.\nfn f(a: string, b: int = 1 + 1) -> string:\n  a`;
  const { value } = read(text, none);
  assert.equal(value.about, "What it's for.");
  assert.equal(value.signature, 'f(a: string, b: int = 1 + 1) -> string');
  assert.equal(signatureOf(reader(text).fn(), text), value.signature);
  assert.equal(value.mark, undefined);
  assert.equal(callFor(value.fn), 'f("some text")');
  assert.equal(callFor(read('fn g(a: any, b: datetime) -> any:\n  a', none).value.fn), 'g(null, "2026-12-21")');
  const clock = { name: 'f', text: f('now()') };
  const calls = { name: 'g', text: 'fn g() -> any:\n  f(1)' };
  const known = knownWith([clock, calls, { name: 'broken', text: 'fn' }]);
  assert.equal(read(calls.text, known).value.mark, 'clock');
  assert.equal(read(f('random()'), none).value.mark, 'random');
  assert.equal(known.has('broken'), false);
  // luck is worse than a clock
  assert.equal(read(f('[now(), random()]'), none).value.mark, 'random');
  assert.equal(read(f('[random(), now()]'), none).value.mark, 'random');
});

/* ---------- while you type ---------- */

test('what could come next', () => {
  /** The words for the place with the | in it. */
  const next = (marked) => {
    const at = marked.indexOf('¦');
    const { from, words } = suggest(marked.replace('¦', ''), at, none);
    return [marked.slice(from, at), ...words.map((w) => w.word)];
  };
  assert.deepEqual(next('fn f(a: st¦'), ['st', 'string']);
  assert.deepEqual(next('fn f(a: ¦').slice(0, 3), ['', 'string', 'int']);
  assert.deepEqual(next('fn f(a: int) -> b¦'), ['b', 'bool']);
  for (const quiet of ['fn na¦', 'fn f(na¦', 'fn f(a: int, na¦', '-- up¦', f('"up¦'), f('let na¦'), f('¦'), f('upper¦'), f('return¦'), '{- up¦', '{- a\n  up¦ -}'])
    assert.equal(next(quiet).length, 1, quiet);
  assert.ok(next(f('uppe¦')).includes('upper'));
  assert.ok(next(`{- why -}\n${f('uppe¦')}`).includes('upper'));
  assert.equal(next(f('a | ¦')).length, 9);
  const own = 'fn f(subject: string) -> string:\n  let subtle = 1\n  sub¦';
  assert.deepEqual(next(own).slice(0, 3), ['sub', 'subject', 'subtle']);
  assert.ok(!next(own.replace('  sub¦', '  1 | sub¦')).includes('subject'));
});

/* ---------- what's kept ---------- */

const service = () => exampleConnection().open('functions', 'Acme', 'main');
const refused = (promise, words) => assert.rejects(promise, (e) => words.test(e.message) || assert.fail(e.message));
const one = async (functions, name) => (await functions.list()).functions.find((f) => f.name === name);

test('only what reads back as the same can be kept as a test', async () => {
  const functions = service();
  const loose = async (call) => (await functions.run(call)).loose;
  for (const call of ['1 + 1', '"\u0001"', '"a\\n\\"\\{"', 'as_float("nan")', '[1.0, {a: null}]', 'now()', 'as_datetime("2026-03-15T10:00:00+05:30")', '""'])
    assert.equal(await loose(call), undefined, call);
  for (const call of ['-9223372036854775807 - 1', 'x => x', '[x => x]', 'random()', 'range(0, 5000)']) assert.equal(await loose(call), true, call);
  assert.equal(await loose('1 / 0'), undefined);
});

test('the example has four, and every test in them is right', async () => {
  const functions = service();
  const { functions: all, runs, stands } = await functions.list();
  assert.deepEqual(all.map((f) => `${f.name} ${f.from} ${f.versions.length} ${f.usedBy}`), [
    'days_waiting code 0 is_overdue,waiting_note',
    'is_overdue code 0 ',
    'clean_subject here 2 ',
    'waiting_note here 1 ',
  ]);
  assert.ok(runs.includes('upper') && !runs.includes('json::parse'));
  assert.match(stands, /29 December 2026/);
  for (const f of all) assert.ok((await functions.test(f)).every((t) => t.right), f.name);
  // the other tenants only have what's in your code
  const { functions: other } = await exampleConnection().open('functions', 'Globex', 'main').list();
  assert.equal(other.length, 2);
});

test('saving keeps a version, and only when the text is another one', async () => {
  const functions = service();
  await functions.save({ name: '', text: f('a + 1'), tests: [{ call: 'f(1)', gives: '2' }] });
  assert.equal((await one(functions, 'f')).versions.length, 1);
  await functions.save({ name: 'f', text: f('a + 1'), tests: [] });
  assert.deepEqual([(await one(functions, 'f')).versions.length, (await one(functions, 'f')).tests], [1, []]);
  await functions.save({ name: 'f', text: f('a + 2'), tests: [] });
  const { versions } = await one(functions, 'f');
  assert.deepEqual(versions.map((v) => v.text), [f('a + 2'), f('a + 1')]);
  await functions.remove('f');
  assert.equal(await one(functions, 'f'), undefined);
});

test('what it refuses to save', async () => {
  const functions = service();
  const save = (name, text, tests = []) => functions.save({ name, text, tests });
  const called = (name) => f('a', `fn ${name}(a: int) -> any`);
  await refused(save('', f('b')), /./);
  await refused(save('is_overdue', called('is_overdue')), /comes from your code/);
  await refused(save('clean_subject', called('other')), /called clean_subject.*make a new function/);
  await refused(save('', called('upper')), /DTL has a upper already/);
  await refused(save('', called('new')), /can't be called new/);
  await refused(save('', called('clean_subject')), /already a function called clean_subject/);
  await refused(save('', f('a'), [{ call: 'f(1)', gives: '2' }]), /f\(1\) doesn't give what its test says/);
  await refused(save('', f('a'), [{ call: 'f(', gives: '2' }]), /f\( doesn't give/);
  // what the example can't run stops nobody
  await save('', f('json::parse("1")'), [{ call: 'f(1)', gives: '1' }]);
  await save('', f('f(a)', 'fn g(a: int) -> any'));
  await refused(save('f', f('a', 'fn f(a: int, b: int) -> any')), /g calls it and would stop working/);
});

test('what it refuses to take out', async () => {
  const functions = service();
  await refused(functions.remove('is_overdue'), /comes from your code/);
  await functions.save({ name: '', text: f('clean_subject("a")'), tests: [] });
  await refused(functions.remove('clean_subject'), /f calls it/);
  await functions.remove('f');
  await functions.remove('clean_subject');
  assert.equal((await functions.list()).functions.length, 3);
});

test('a call runs what you are writing, and what is kept', async () => {
  const functions = service();
  assert.deepEqual(await functions.run('clean_subject(" a ")'), { value: '"a"', type: 'string' });
  const mine = { name: 'clean_subject', text: f('"mine"', 'fn clean_subject(a: string) -> string') };
  assert.equal((await functions.run('clean_subject(" a ")', mine)).value, '"mine"');
  assert.equal((await functions.run('clean_subject(" a ")', { ...mine, text: 'fn' })).kind, 'mistake');
  assert.equal((await functions.run('clean_subject(')).kind, 'mistake');
  const [bad] = await functions.test({ ...mine, text: 'fn', tests: [{ call: '1', gives: '1' }] });
  assert.deepEqual([bad.right, bad.gave.kind], [false, 'mistake']);
  const [odd] = await functions.test({ ...mine, tests: [{ call: '1', gives: '(' }] });
  assert.equal(odd.gave.kind, 'mistake');
});
