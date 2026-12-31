// The part of DTL that Studio reads and the example runs. Lotaki's own cases say what's right, and the rest
// is about what you see: mistakes, what could come next, the colours, and what gets saved.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { readdirSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { test } from 'node:test';
import { ROOT } from '../lib.mjs';
// this teaches Node to read Studio's files
import '../../scripts/read-edition.mjs';

const { BUILT_IN, callOf, callWith, FAMILIES, filled, follow, givenIn, knownWith, leastOf, read, readCall, reader, shapeOf, signatureOf, suggest } = await import(
  '../../plugins/functions/share/index.ts'
);
const { agree, checkOf, Later, resultOf, RUNS, shown, Stopped, valueOf } = await import('../../connections/example/run-function.ts');
const { exampleConnection } = await import('../../connections/example/index.ts');

const CASES = path.join(ROOT, '../docs/spec/cases/dtl');
const NOW = Date.UTC(2026, 11, 29, 18);
const outcomeOf = (...call) => resultOf(...call).outcome;
/** A long text in DTL: ten of these, and that so many times. */
const row = (sign, times) => `(range(0, ${times}) | map(x => "${sign.repeat(10)}") | join(""))`;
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
const REWORDED = {
  as_bool: 'Whether the value counts as true',
  dt_add: 'Adds seconds, minutes, hours, days, weeks, months or years',
  dt_format: 'Replaces YYYY, YY, MM, DD, HH, mm, ss',
  format_percent: 'Writes a number as a percentage',
  'hash::md5': 'MD5 digest as lowercase hex',
  'hash::sha1': 'SHA-1 digest as lowercase hex',
  pad_left: 'Fills up the start to a length',
  pad_right: 'Fills up the end to a length',
  random: 'Random number in [0, 1)',
  seq: 'Whole numbers from start to end, end left out. Goes down when start is larger. More than 10 million entries is an error',
  sort: 'Sorts upwards, or downwards with "desc"',
  sort_by: 'Sorts by a field name or by what a lambda returns for each element, descending when dir is "desc". Stable; nulls last',
  start_of: 'Start of the minute, hour, day, week, month or year',
  stdev: 'Standard deviation',
  to_string: 'Any value as a text',
  variance: 'Variance',
};
test('the reference says what the specification says', () => {
  assert.equal(rows.length, 224);
  const wrong = [];
  const differ = {};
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
    if (fn.about !== about.replace(/`|\*\*/g, '').replace(/\.$/, '')) differ[fn.name] = fn.about;
  }
  assert.deepEqual(wrong, []);
  assert.deepEqual(differ, REWORDED);
});
const WARNS = {
  as_bool: `A text that says false is true, because any text that isn't empty counts as true. Compare with == "true" instead.`,
  random: "Anyone can guess what comes next, so don't make a secret with it.",
  format_percent: 'It multiplies by 100 only between -1 and 1. So 0.99 becomes 99.0%, and 1 becomes 1.0%.',
  pad_left: "A text that's longer gets cut, and keeps its end.",
  pad_right: "A text that's longer gets cut, and keeps its start.",
  stdev: 'It takes the list as the whole population, not as a sample of it.',
  variance: 'It takes the list as the whole population, not as a sample of it.',
  business_days_between: 'It counts Monday to Friday, and knows no holidays.',
  dt_add: '31 January plus a month is 3 March, because February has no 31st.',
  dt_subtract: '31 March minus a month is 3 March, because February has no 31st.',
  start_of: 'A week starts on Sunday.',
  'hash::md5': 'Only for matching what an older system made. It protects nothing.',
  'hash::sha1': 'Only for matching what an older system made. It protects nothing.',
};
test('what it warns about is so', () => {
  assert.deepEqual(Object.fromEntries([...BUILT_IN.values()].filter((f) => f.warn).map((f) => [f.name, f.warn])), WARNS);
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
    [`let a = ${row('x', 1000)} in range(0, 1700) | map(x => a) | join("")`, 'That text is longer than 16 MiB.'],
    // spaces go at both ends, and not in the middle
    ['trim("\\t\\n a  b \u3000")', '"a  b"'],
    ['trim(" \\n ")', '""'],
    ['as_float("1_0.") + as_float(".5e1") + as_float("1_2.3_4") + as_float("7")', '34.34'],
    [`as_float("${'12a'.repeat(200)}")`, `"${'12a'.repeat(200).slice(0, 199)}...${'12a'.repeat(200).slice(-83)}" isn't a number.`],
    ['as_float("1..2")', '"1..2" isn\'t a number.'],
    ['as_float("0x1.8p1") + as_float("0x10p0")', '19.0'],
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

/** What each call gives, from a program of its own. One that hangs is stopped after a minute, and then this says which. */
function inTime(calls) {
  const share = new URL('../../plugins/functions/share/index.ts', import.meta.url).href;
  const runner = new URL('../../connections/example/run-function.ts', import.meta.url).href;
  const program = `
    import '${new URL('../../scripts/read-edition.mjs', import.meta.url).href}';
    const { knownWith, readCall } = await import('${share}');
    const { resultOf } = await import('${runner}');
    const [{ writeSync }, none] = [await import('node:fs'), knownWith([])];
    for (const call of ${quote(calls)}) {
      const { value, why } = resultOf(readCall(call, none).value, new Map(), 0).outcome;
      writeSync(1, JSON.stringify((value ?? why).slice(-60)) + '\\n');
    }`;
  const { stdout, stderr, status } = spawnSync(process.execPath, ['--input-type=module', '-e', program], { cwd: ROOT, timeout: 60_000, encoding: 'utf8' });
  // it broke, and didn't hang
  assert.ok(!status, stderr);
  const gave = stdout.trim().split('\n').filter(Boolean).map((line) => JSON.parse(line));
  return calls.map((call, i) => [call, gave[i] ?? 'nothing, in a minute']);
}
test('what would hold up the page is stopped', () => {
  const long = `let a = ${row('x', 4096)} in`;
  const stopped = [
    `${long} range(0, 100000) | map(x => upper(a)) | len`,
    `${long} range(0, 100000) | map(x => a < a) | len`,
    'let a = range(0, 100000) in range(0, 100000) | map(x => a == a) | len',
    'let a = range(0, 100000) in range(0, 100000) | map(x => sum(a)) | len',
    'let a = range(0, 100000) in range(0, 100000) | map(x => "{a}") | len',
    // each entry of a list in a text is a step, also when the text is short
    'let a = range(0, 100) | map(x => 1) in range(0, 12000) | map(x => "{a}") | len',
    'range(0, 600000)',
    // a short text counts too
    `let a = ${row('x', 90)} in range(0, 190000) | map(x => upper(a)) | len`,
  ];
  for (const [call, gave] of inTime(stopped)) assert.match(gave, /more than a million steps/, call);
});
test('ten times the length takes no hundred times as long', () => {
  const fine = {
    'unique(range(0, 30000)) | len': '30000',
    [`trim("x" ++ ${row(' ', 40000)} ++ "x") | len`]: '400002',
    [`"x" ++ ${row(' ', 40000)} ++ "x" | normalize_space | len`]: '3',
    [`is_blank(${row(' ', 40000)} ++ "x")`]: 'false',
    [`as_float(${row('1', 40000)} ++ "x")`]: `${'1'.repeat(42)}x" isn't a number.`,
    [`as_float("0x" ++ ${row('a', 40000)} ++ "x")`]: `${'a'.repeat(42)}x" isn't a number.`,
  };
  assert.deepEqual(Object.fromEntries(inTime(Object.keys(fine))), fine);
});

test('what each part of a function made of the value', () => {
  const stepsOf = (text, call) => {
    const known = knownWith([{ name: 'f', text }]);
    const { fn } = read(text, known).value;
    const { steps } = outcomeOf(readCall(call, known).value, new Map([['f', fn]]), NOW, { fn, text });
    return steps?.map(({ text, name, by, gives }) => [name, text, by, gives]);
  };
  const LINES = 'fn f(a: int) -> any:\n  let b = a | (x => x + 1) | abs\n  return [b,\n    "|  |"]';
  assert.deepEqual(stepsOf(LINES, 'f(1)'), [
    [undefined, 'a', undefined, '1'],
    [undefined, '(x => x + 1)', undefined, '2'],
    ['b', 'abs', 'abs', '2'],
    [undefined, '[b,\n"|  |"]', undefined, '[2, "|  |"]'],
  ]);
  assert.equal(stepsOf(LINES, '1 + 1'), undefined);
  // the last one counts, and nothing in it is from the one before
  const HALF = 'fn f(a: int) -> int:\n  a | (x => 10 / x) | floor';
  assert.deepEqual(stepsOf(HALF, 'f(f(100))').map((s) => s[3]), ['0.0', undefined, undefined]);
  assert.deepEqual(stepsOf(HALF, 'f(2) + f(5)').map((s) => s[3]), ['5', '2', '2.0']);
  // the page has room for the beginning
  const LONG = 'fn f(a: int) -> any:\n  range(0, a) | map(x => "abc") | join("")';
  const [list, texts, joined] = stepsOf(LONG, 'f(100)').map((s) => s[3]);
  assert.equal(list, '[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, ...]');
  assert.ok(texts.endsWith('"abc", ...]'), texts);
  assert.equal(joined, `"${'abc'.repeat(67).slice(0, 200)}..."`);
});

test('what a step says about its value', () => {
  /** Each step without its text, for one that takes `a`. */
  const said = (body, call = 'f(1)', head = 'fn f(a: any) -> any') => {
    const text = `${head}:\n  ${body}`;
    const known = knownWith([{ name: 'f', text }]);
    const { fn } = read(text, known).value;
    return outcomeOf(readCall(call, known).value, new Map([['f', fn]]), NOW, { fn, text }).steps.map(({ text: _, ...rest }) => rest);
  };
  const TWELVE = '0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11';
  // both begin the same, and they aren't the same
  assert.deepEqual(said('range(0, 20) | filter(x => x < 15) | filter(x => x < 15)'), [
    { gives: `[${TWELVE}, ...]`, long: 20 },
    { gives: `[${TWELVE}, ...]`, long: 15, by: 'filter' },
    { gives: `[${TWELVE}, ...]`, long: 15, by: 'filter', stays: true },
  ]);
  const long = `"${'x'.repeat(300)}"`;
  const [all, cut, length] = said('a | truncate(250) | len', `f(${long})`);
  assert.deepEqual([all.gives === cut.gives, all.long, cut.long, cut.stays, length.gives], [true, 300, 250, undefined, '250']);
  // a sign that takes two places in the browser is one, and isn't cut in half
  const [smile] = said('a', `f("${'😀'.repeat(201)}")`);
  assert.deepEqual(smile, { gives: `"${'😀'.repeat(200)}..."`, long: 201 });
  assert.deepEqual(said('a | (x => x * 1.0) | (x => [x])', 'f(8)').map((s) => [s.gives, s.stays]), [['8', undefined], ['8.0', undefined], ['[8.0]', undefined]]);
  assert.deepEqual(said('a | (x => x)', 'f([1.0, {b: null}])')[1], { gives: '[1.0, {b: null}]', stays: true });
  // it changed, behind what there's room for
  const kinds = (body, call) => said(body, call).map((s) => (s.stays ? 'stays' : s.further ? 'further' : 'other'));
  assert.deepEqual(kinds('range(0, 20) | map(x => if x > 13 then x * 1.0 else x) | (x => x)'), ['other', 'further', 'stays']);
  assert.deepEqual(kinds('[range(0, 20)] | map(x => filter(x, y => y < 15))'), ['other', 'further']);
  const MOMENTS = `[${'1, '.repeat(12)}as_datetime("2026-12-21T10:00:00Z")]`;
  assert.deepEqual(kinds(`a | (x => ${MOMENTS.replace('10:00:00Z', '11:00:00+01:00')})`, `f(${MOMENTS})`), ['other', 'further']);
  assert.deepEqual(kinds(`a | (x => ${MOMENTS})`, `f(${MOMENTS})`), ['other', 'stays']);
  assert.deepEqual(kinds('a | (x => {b: 8, c: 1})', 'f({b: 8, c: 1})'), ['other', 'stays']);
  const LETTERS = (last) => `{${[...'abcdefghijklm'].map((k) => `${k}: ${k === 'm' ? last : '1'}`).join(', ')}}`;
  assert.deepEqual(kinds(`a | (x => ${LETTERS('8.0')})`, `f(${LETTERS('8')})`), ['other', 'further']);
  assert.deepEqual(kinds('as_float("nan") | (x => x)'), ['other', 'stays']);
  assert.deepEqual(kinds('a * 1.0 | (x => -x)', 'f(0)'), ['other', 'other']);
  // too large to compare, so it doesn't say they're the same
  const eight = `[${Array(8).fill('r').join(', ')}]`;
  assert.deepEqual(kinds(`let r = range(0, 150000)\n  ${eight} | (x => ${eight})`), ['other', 'other', 'other']);
  // what's in it is shortened as well, and so is a large object
  assert.equal(said('[range(0, 20), {b: range(0, 20)}]')[0].gives, `[[${TWELVE}, ...], {b: [${TWELVE}, ...]}]`);
  const many = (n) => `{${Array.from({ length: n }, (_, i) => `k${String(9999 - i)}: ${i}`).join(', ')}}`;
  assert.match(said('a', `f(${many(20)})`)[0].gives, /^\{k9980: 19, .*k9991: 8, \.\.\.\}$/);
  assert.equal(said('a', `f(${many(20)})`)[0].long, 20);
  assert.match(said('a', `f(${many(1001)})`)[0].gives, /^\{k9999: 0, k9998: 1, .*, \.\.\.\}$/);
  // once there's enough, it stops
  const wide = said('a | map(x => a)', `f([${Array(12).fill(long).join(', ')}])`);
  assert.ok(wide.every(({ gives }) => gives.length < 1300 && gives.endsWith(', ...]')), wide.map((s) => s.gives.length));
  const key = 'k'.repeat(300);
  assert.equal(said('a', `f({${key}: 1})`)[0].gives, `{"${'k'.repeat(200)}...": 1}`);
  // the names count too, so with long ones there's room for fewer
  const names = Array.from({ length: 12 }, (_, i) => `${'n'.repeat(180)}${i + 10}: 1`).join(', ');
  const [wordy] = said('a', `f({${names}})`);
  assert.ok(wordy.gives.length < 1300 && wordy.gives.endsWith(', ...}') && wordy.long === 12, wordy.gives.length);
  // it says how long it is whenever it's shorter here, and only then
  assert.deepEqual(said('a', `f("${'😀'.repeat(150)}")`)[0], { gives: `"${'😀'.repeat(150)}"` });
  assert.deepEqual(said('a', `f("${'😀'.repeat(200)}")`)[0], { gives: `"${'😀'.repeat(200)}"` });
  assert.deepEqual(said('a', 'f("...")')[0], { gives: '"..."' });
  // with many steps there's less room for each, and always some
  const lines = (call) => said('a\n'.repeat(2999).replaceAll('\n', '\n  ') + 'a', call);
  for (const [value, gives, long] of [
    [`"${'x'.repeat(100)}"`, `"${'x'.repeat(60)}..."`, 100],
    [`"${'x'.repeat(60)}"`, `"${'x'.repeat(60)}"`, undefined],
    // written, a new line takes two
    [`"${'\\n'.repeat(100)}"`, `"${'\\n'.repeat(30)}..."`, 100],
    [`{${'k'.repeat(150)}: 1, b: 2}`, `{b: 2, "${'k'.repeat(60)}...": 1}`, undefined],
    [`{${'k'.repeat(150)}: 1, z: 2}`, `{"${'k'.repeat(60)}...": 1, ...}`, 2],
  ]) {
    const all = lines(`f(${value})`);
    assert.equal(all.length, 3000);
    assert.deepEqual([all[0].gives, all[0].long, all[2999].gives], [gives, long, gives]);
  }
  // a lambda with the name of a function is no function, and anything else with that name takes nothing from it
  assert.deepEqual(said('let abs = x => x + 1\n  a | abs').map((s) => [s.gives, s.by]), [['a lambda', undefined], ['1', undefined], ['2', undefined]]);
  assert.deepEqual(said('let abs = 3\n  a | abs').map((s) => s.by), [undefined, undefined, 'abs']);
  assert.deepEqual(said('let abs = a / 0\n  a | abs').map((s) => s.by), [undefined, undefined, 'abs']);
  // where it went wrong, and what comes behind that
  const ends = (body, call) => said(body, call).map((s) => (s.stopped ? 'stopped' : (s.gives ?? 'not there')));
  assert.deepEqual(ends('a\n  a / 0 | abs\n  a'), ['1', 'stopped', 'not there', 'not there']);
  assert.deepEqual(ends('a / 0\n  a'), ['stopped', 'not there']);
  assert.deepEqual(ends('return a\n  a + 1'), ['1', 'not there']);
  // it went wrong after it, so nothing in it did
  assert.deepEqual(ends('return a\n  a + 1', 'f(1) / 0'), ['1', 'not there']);
});
test('watching the steps takes no answer away, and holds up nothing', () => {
  const copies = (value, n) => `fn f(a: any) -> any:\n  let b0 = ${value}\n${Array.from({ length: n }, (_, i) => `  let b${i + 1} = b${i} | (x => {c: x})\n`).join('')}  1`;
  for (const [text, call] of [
    [copies('[range(0, 150000)]', 8), 'f(1)'],
    [copies('{a: a, b: a, c: a}', 60), `f(${row('x', 10000)})`],
    // the names of what's in an object can be long as well
    [copies(`{${Array.from({ length: 40 }, (_, i) => `"${'x'.repeat(100_000)}${i}": a`).join(', ')}}`, 3), 'f(1)'],
    // many brackets on many lines, and many lines
    [`fn f(a: any) -> any:\n  let b0 = a\n${Array.from({ length: 60 }, (_, i) => `  let b${i + 1} = ${'['.repeat(200)}b${i}${']'.repeat(200)}\n`).join('')}  1`, 'f(1)'],
    [`fn f(a: any) -> any:\n${`  range(0, 12) | map(x => "${'y'.repeat(150)}")\n`.repeat(2000)}  1`, 'f(1)'],
  ]) {
    const known = knownWith([{ name: 'f', text }]);
    const { fn } = read(text, known).value;
    const start = process.cpuUsage();
    const { value, steps } = outcomeOf(readCall(call, known).value, new Map([['f', fn]]), NOW, { fn, text });
    assert.equal(value, '1');
    const size = steps.reduce((all, { gives }) => all + gives.length, 0);
    assert.ok(size < 700_000, `${size} letters`);
    // only its own work counts, so it makes no difference how busy the computer is
    const took = process.cpuUsage(start).user / 1000;
    assert.ok(took < 1000, `${took} ms`);
  }
});

test('what goes into a call, and the other way round', () => {
  assert.deepEqual(givenIn('f(1, "a,b", [1, {a: 2}], max(1, 2))', ['f']), ['1', '"a,b"', '[1, {a: 2}]', 'max(1, 2)']);
  assert.deepEqual(givenIn('f ( ) ', ['f']), []);
  assert.deepEqual(givenIn('f(1,)', ['f']), ['1']);
  // a hole stays one, or what's behind it would go in somewhere else
  assert.deepEqual(givenIn('f(1,,2)', ['f']), ['1', '', '2']);
  assert.deepEqual(givenIn('json::parse("1")', ['json::parse']), ['"1"']);
  assert.deepEqual(givenIn('g(1)', ['f', undefined, 'g']), ['1']);
  for (const other of ['', '1', 'f', 'g(1)', 'f(1) + 1', 'f(1)(2)', '(f)(1)', 'f("a', 'f(', 'f(1', 'f(1))']) assert.equal(givenIn(other, ['f']), undefined, other);
  const takes = [{ name: 'a' }, { name: 'b', start: '7' }, { name: 'c' }, { name: 'd', canSkip: true }];
  assert.deepEqual([leastOf(takes), leastOf([]), leastOf(takes.slice(0, 2))], [3, 0, 1]);
  assert.equal(callWith('f', takes, ['1', '', ' 2 ', '']), 'f(1, 7, 2)');
  assert.equal(callWith('f', takes, ['', '', '', '4']), 'f(null, 7, null, 4)');
  assert.equal(callWith('f', takes, []), 'f(null, 7, null)');
  assert.equal(callWith('f', [], []), 'f()');
});
test('a field takes one whole value', () => {
  const takes = [{ name: 'a' }, { name: 'b', start: '7' }, { name: 'c', canSkip: true }];
  const made = (...given) => {
    const { call, wrong } = callOf('f', takes, given);
    return wrong ? [call, wrong.at, wrong.why] : call;
  };
  for (const fine of ['1', '"a, b"', '[1, 2]', '{a: 1}', 'x => x', '(x, y) => x', '> 1', 'a | b', 'if a then 1 else 2', '{- why -} 1', ' 1 '])
    assert.equal(made(fine, '', '2'), `f(${fine.trim().replace('{- why -} ', '')}, 7, 2)`);
  // a comment behind it would take the bracket along
  assert.equal(made('1 -- one', '2 {- two -}', '3 -- three'), 'f(1, 2, 3)');
  assert.deepEqual(made('1, 2', '', ''), ['f(1, 2)', 0, "a: There's more here than one value."]);
  assert.deepEqual(made('[1', '2], 3', ''), ['f([1, 2], 3)', 0, "a: There's a ] missing here."]);
  assert.deepEqual(made('1', '2)', ''), ['f(1, 2))', 1, "b: There's more here than one value."]);
  assert.deepEqual(made('1', '-- two', '')[2], 'b: A value goes here.');
  assert.deepEqual(made('"a', '', '')[2], 'a: This text has no quote at its end.');
});
test('what one starts with can need another', () => {
  const shape = shapeOf(['fn f(a: int, b: int = a + 1, c: int = 5, d: any = x => x) -> any:\n  a'], none);
  assert.deepEqual(shape.takes, [
    { name: 'a', type: 'int', start: undefined, leans: false },
    { name: 'b', type: 'int', start: 'a + 1', leans: true },
    { name: 'c', type: 'int', start: '5', leans: false },
    { name: 'd', type: 'any', start: 'x => x', leans: false },
  ]);
  const made = (...given) => callOf('f', shape.takes, given);
  // left out at the end, the function works it out
  assert.deepEqual(made('10', '', '', ''), { call: 'f(10)' });
  assert.deepEqual(made('10', '3', '9', ''), { call: 'f(10, 3, 9)' });
  const { wrong } = made('10', '', '9', '');
  assert.deepEqual(wrong, { at: 1, why: 'Fill in b too. It starts with a + 1, and only the function itself can work that out.' });
});
test('what a function looks like while you write it', () => {
  const NOTE = 'fn note(a: string, b: int = 2, c: bool, d: any) -> any:\n  a';
  const shape = shapeOf(['fn note(', NOTE, 'fn other() -> int:\n  1'], none);
  // one that starts with something counts too, when another comes behind it
  assert.deepEqual([shape.name, shape.call, shape.from, shape.takes.length], ['note', 'note("some text", 2, true, null)', NOTE, 4]);
  // what it does makes no difference
  assert.equal(shapeOf(['fn g() -> any:\n  nobody(1)'], none).name, 'g');
  assert.deepEqual(shapeOf(['fn', ''], none), { name: '', call: '' });
});
/** What goes in, with only a name. */
const named = (names) => names.map((name) => ({ name }));
/** The values in the fields after each of these, one after another. At first it's the name in capitals. */
function typed(...all) {
  let given = filled(undefined, named(all[0]), all[0].map((name) => name.toUpperCase()));
  for (const names of all.slice(1)) given = follow(given, named(names));
  return given.now.map((one) => one.value).join();
}
test('what you filled in stays in its field', () => {
  const AB = ['a', 'b'];
  assert.equal(typed(AB, ['x', 'a', 'b']), ',A,B');
  assert.equal(typed(AB, ['b', 'a']), 'B,A');
  // one after the other they only get other names
  assert.equal(typed(AB, ['b', 'b'], ['b', 'a']), 'A,B');
  assert.equal(typed(AB, ['a'], AB), 'A,B');
  assert.equal(typed(AB, [], AB), 'A,B');
  assert.equal(typed(['a'], AB), 'A,');
  assert.equal(typed(AB, ['a', 'x']), 'A,B');
  assert.equal(typed(AB, ['x', 'y']), 'A,B');
  // a new one with an old name takes nothing away from the one that had it
  assert.equal(typed(AB, ['c', 'b'], ['c', 'b', 'a']), 'A,B,');
  // what's in sight goes before what was taken out
  assert.equal(typed(['a', 'b', 'c'], ['a', 'c'], ['a', 'b']), 'A,C');
  assert.equal(typed(AB, ['c', 'b'], ['a', 'b'], ['a', 'c']), 'A,B');
  // two other names, and then the ones it had
  assert.equal(typed(AB, ['a', 'c'], ['b', 'c']), 'A,B');
  assert.equal(typed(AB, ['a', 'c'], ['b', 'c'], AB), 'A,B');
  // some of them move and one gets another name
  assert.equal(typed(['a', 'b', 'c'], ['c', 'x', 'a']), 'C,B,A');
  // one that was taken out comes back when you type its name, and not into a longer one
  assert.equal(typed(AB, ['a'], ['a', 'x'], ['a', 'b']), 'A,B');
  assert.equal(typed(AB, ['a'], ['a', 'b'], ['a', 'ba']), 'A,');
  assert.equal(typed(AB, ['a'], ['a', 'b'], ['a', 'ba'], ['a', 'b']), 'A,B');
  assert.equal(typed(['a', 'b', 'c'], ['a', 'c'], ['a', 'b', 'c'], ['a', 'x', 'c']), 'A,B,C');
  assert.equal(typed(AB, [], AB, ['a', 'ba']), 'A,');
  // back with everything, and then nothing is left over for a new one
  assert.equal(typed(AB, [], AB, ['x', 'b'], ['x', 'b', 'a']), 'A,B,');
  // of two that had this name, the last one comes back
  assert.equal(typed(AB, ['b'], ['a'], [], ['a']), 'B');
  // once you went on with another one, it's there for good
  assert.equal(typed(['a', 'b', 'c'], ['a', 'c'], ['a', 'b', 'c'], ['x', 'b', 'c'], ['x', 'ba', 'c']), 'A,B,C');
  assert.equal(typed(['a', 'b', 'c'], ['c'], ['b', 'c'], ['b', 'x'], ['ba', 'x']), 'B,C');
  const one = filled(follow(filled(undefined, named(AB), ['1', '2']), named(['b'])), named(['b']), ['3']);
  assert.deepEqual(follow(one, named(AB)).now.map(({ value }) => value), ['1', '3']);
  assert.deepEqual(filled(undefined, named(AB), ['1']).now, [{ name: 'a', value: '1' }, { name: 'b', value: '' }]);
});
test('and also while you type, letter by letter', () => {
  const NAMES = ['a', 'b', 'an', 'ab', 'id', 'account', 'day', 'days', 'other_days', 'y', 's'];
  let seed = 7;
  const upTo = (n) => ((seed = (seed * 48271) % 2147483647), seed % n);
  for (let run = 0; run < 400; run++) {
    // what's in the text, with the value that belongs to it
    let fields = [...new Set([NAMES[upTo(11)], NAMES[upTo(11)], NAMES[upTo(11)]])].map((name, i) => ({ name, value: `${i + 1}` }));
    let given = filled(undefined, fields, fields.map((f) => f.value));
    const said = [];
    const type = (names) => {
      said.push(names);
      given = follow(given, named(names));
    };
    for (let step = 0; step < 6; step++) {
      const i = upTo(fields.length);
      const free = NAMES.filter((name) => !fields.some((f) => f.name === name));
      const to = free[upTo(free.length)];
      const at = (name) => fields.map((f, k) => (k === i ? name : f.name));
      if (upTo(2)) {
        // another name for one of them, the old one taken out first
        for (let n = fields[i].name.length - 1; n >= 0; n--) type(at(fields[i].name.slice(0, n)));
        for (let n = 1; n <= to.length; n++) type(at(to.slice(0, n)));
        fields = fields.map((f, k) => (k === i ? { ...f, name: to } : f));
      } else {
        // a new one in front of it
        for (let n = 1; n <= to.length; n++) type(at(to.slice(0, n) + fields[i].name));
        fields = fields.toSpliced(i, 0, { name: to, value: '' });
        type(fields.map((f) => f.name));
      }
      assert.deepEqual(given.now.map((f) => f.value), fields.map((f) => f.value), JSON.stringify(said));
    }
  }
});

test('a test is right when both sides are equal, or written the same', () => {
  const check = (call, wanted) => checkOf(readCall(call, none).value, readCall(wanted, none).value, new Map(), NOW);
  assert.deepEqual(check('1 + 1', '2.0'), { right: true, gave: { value: '2', type: 'int' } });
  assert.equal(check('as_float("nan")', 'as_float("nan")').right, true);
  assert.deepEqual(check('1 + 1', '3'), { right: false, gave: { value: '2', type: 'int' } });
  assert.equal(check('1 / 0', '3').gave.kind, 'stopped');
  assert.equal(check('1', '1 / 0').right, false);
});

test('one that is too deep to write down says so', () => {
  const text = `fn f(a: any) -> any:\n  let b0 = a\n${Array.from({ length: 100 }, (_, i) => `  let b${i + 1} = ${'['.repeat(200)}b${i}${']'.repeat(200)}\n`).join('')}  b100`;
  const known = knownWith([{ name: 'f', text }]);
  const yours = new Map([['f', read(text, known).value.fn]]);
  const call = (words) => readCall(words, known).value;
  assert.deepEqual(outcomeOf(call('f(1)'), yours, NOW), { why: 'This is too deep in itself for this example.', kind: 'stopped' });
  assert.equal(checkOf(call('f(1)'), call('1'), yours, NOW).right, false);
});
test('what was worked out before takes nothing from the next one', () => {
  // writing one of these down leaves too little to compare them with
  const long = (last) => resultOf(readCall(`[range(0, 400000), ${last}]`, none).value, new Map(), NOW);
  assert.equal(agree(long('8'), long('8.0')), true);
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
  assert.equal(shapeOf([text], none).call, 'constructor(null)');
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
  assert.equal(shapeOf([text], none).call, 'f("some text")');
  assert.equal(shapeOf(['fn g(a: any, b: datetime) -> any:\n  a'], none).call, 'g(null, "2026-12-21")');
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
  // what looks like a comment and isn't one
  for (const before of ['let t = "{-a}"', 'let t = 1 -- not {- a comment', 'let t = "\\"{-"', 'let t = "a -- b"', 'let t = "{upper("{-1}")}"', 'let t = "{4} {{b: 1}}"', 'let t = {b: "}"}', '"it goes on', '"and {here', '{- "a -} let t = 1', '{- {- -} -} let t = 1'])
    assert.ok(next(f(`${before}\n  uppe¦`)).includes('upper'), before);
  assert.ok(next(f('"a -- b" | uppe¦')).includes('upper'));
  assert.ok(next(f('"{uppe¦')).includes('upper'));
  for (const before of ['"{"', '"{1} ', '"\\"', '{b: "', '{- {- -}', '{- "-', '1 --', '"a" -- "'])
    assert.equal(next(f(`${before} uppe¦`)).length, 1, before);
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
  for (const [why, calls] of Object.entries({
    other: ['-9223372036854775807 - 1', 'x => x', '[x => x]'],
    long: ['range(0, 5000)', 'range(0, 700) | map(x => "abc")'],
    // also when luck would give the same twice
    random: ['random()', 'random_int(4, 4)', 'random() < 2', 'if true then 1 else random()'],
  }))
    for (const call of calls) assert.equal(await loose(call), why, call);
  const dice = { name: 'dice', text: 'fn dice() -> int:\n  random_int(4, 4)' };
  assert.equal((await functions.run('dice() + 1', dice)).loose, 'random');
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
  for (const name of ['debug', 'Print', 'DEBUG']) await refused(save('', called(name)), new RegExp(`DTL has a ${name} already`));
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
