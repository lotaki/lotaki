import { Refused, type Services } from '@lotaki/studio';
import { BUILT_IN, knownWith, markOfCall, read, readCall, type Fn, type Mine } from '@lotaki/studio/plugins/functions/share';
import { FROM_CODE } from './function-data';
import type { Host } from './index';
import { TODAY } from './rows';
import { agree, checkOf, resultOf, RUNS } from './run-function';

/** The clock stands still, or the days in the example would grow while you look at it. */
const NOW = Date.parse(`${TODAY}T18:00:00Z`);
const TAKEN = new Set([...BUILT_IN.values()].flatMap(({ name, also = [] }) => [name, ...also]));
/** DTL takes these two in any capitals. */
const isTaken = (name: string) => TAKEN.has(name) || /^(?:debug|print)$/i.test(name);
/** A longer answer is no test anybody can read. */
const LONGEST = 2000;
const isFromCode = (name: string) => FROM_CODE.some((f) => f.name === name);

export const functions = (host: Host): Services['functions'] => {
  const { world } = host;
  /** All of yours, with what you're writing in place of the one that's kept. */
  const all = (mine?: Omit<Mine, 'tests'>) => {
    const kept = [...FROM_CODE, ...world.functions].filter((f) => f.name !== mine?.name);
    return mine ? [...kept, mine] : kept;
  };
  /** What there is to call, and how each of yours goes. */
  const ready = (mine?: Omit<Mine, 'tests'>) => {
    const texts = all(mine);
    const known = knownWith(texts);
    const yours = new Map<string, Fn>();
    for (const { text } of texts) {
      const { value } = read(text, known);
      if (value) yours.set(value.fn.name, value.fn);
    }
    return { known, yours, mistake: mine && read(mine.text, known).mistake };
  };
  const callers = (name: string) => {
    const known = knownWith(all());
    return all().filter((f) => known.get(f.name)!.calls!.includes(name));
  };
  const test: Services['functions']['test'] = async (one) => {
    const { known, yours, mistake } = ready(one);
    return one.tests.map(({ call, gives }) => {
      const [a, b] = [readCall(call, known), readCall(gives, known)];
      const why = mistake ?? a.mistake ?? b.mistake;
      if (why) return { right: false, gave: { why: why.message, kind: 'mistake' } };
      return checkOf(a.value!, b.value!, yours, NOW);
    });
  };
  return {
    list: async () => ({
      functions: all().map((f) => ({
        ...f,
        from: isFromCode(f.name) ? 'code' : 'here',
        tests: (f as Mine).tests,
        usedBy: callers(f.name).map((c) => c.name),
        versions: world.functions.find((o) => o.name === f.name)?.versions ?? [],
      })),
      runs: [...RUNS],
      stands: '29 December 2026, 18:00',
    }),
    async save(one) {
      const { known, mistake } = ready(one);
      if (mistake) throw new Refused(mistake.message);
      const { name } = read(one.text, known).value!.fn;
      if (isFromCode(one.name)) throw new Refused(`${one.name} comes from your code, so change it there.`);
      if (one.name && name !== one.name)
        throw new Refused(`This one is called ${one.name}. For one called ${name}, make a new function.`);
      if (isTaken(name)) throw new Refused(`DTL has a ${name} already. Yours needs another name.`);
      if (name === 'new') throw new Refused("A function can't be called new.");
      if (!one.name && all().some((f) => f.name === name)) throw new Refused(`There's already a function called ${name}.`);
      for (const caller of one.name ? callers(name) : []) {
        const { mistake } = read(caller.text, known);
        if (mistake) throw new Refused(`${caller.name} calls it and would stop working. ${mistake.message}`);
      }
      const wrong = (await test(one)).findIndex(({ right, gave }) => !right && (gave.why === undefined || gave.kind !== 'later'));
      if (wrong >= 0) throw new Refused(`${one.tests[wrong].call} doesn't give what its test says.`);
      const before = world.functions.find((f) => f.name === name);
      const versions = before?.versions ?? [];
      const kept = {
        ...one,
        name,
        versions: one.text === before?.text ? versions : [{ text: one.text, by: 'You', when: 'just now' }, ...versions],
      };
      world.functions = before ? world.functions.map((f) => (f === before ? kept : f)) : [...world.functions, kept];
      host.changed();
    },
    async remove(name) {
      if (isFromCode(name)) throw new Refused(`${name} comes from your code, so take it out there.`);
      const [caller] = callers(name);
      if (caller) throw new Refused(`${caller.name} calls it. Change that one first.`);
      world.functions = world.functions.filter((f) => f.name !== name);
      host.changed();
    },
    test,
    async run(call, mine) {
      const { known, yours, mistake } = ready(mine);
      const { value, mistake: inCall } = readCall(call, known);
      const why = mistake ?? inCall;
      if (!value || why) return { why: why!.message, kind: 'mistake' };
      const fn = mine && yours.get(read(mine.text, known).value!.fn.name)!;
      const result = resultOf(value, yours, NOW, fn && { fn, text: mine.text });
      const { outcome } = result;
      if (outcome.why !== undefined) return outcome;
      if (markOfCall(value, known) === 'random') return { ...outcome, loose: 'random' };
      if (outcome.value.length > LONGEST) return { ...outcome, loose: 'long' };
      const again = readCall(outcome.value, known).value;
      return again && agree(result, resultOf(again, yours, NOW)) ? outcome : { ...outcome, loose: 'other' };
    },
  };
};
