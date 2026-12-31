/*
 * The text of a function in DTL, the way docs/spec/dtl.md writes it down: what it's made of, and what's
 * wrong with it. The few forms the example can't run are named as such, so nobody takes them for mistakes.
 */

export type Mistake = {
  at: number;
  length: number;
  message: string;
  hint?: string;
  /** It's fine in Lotaki. Only this example can't do it. */
  later?: boolean;
};
export class Wrong extends Error {
  readonly mistake: Mistake;
  constructor(mistake: Mistake) {
    super(mistake.message);
    this.mistake = mistake;
  }
}
type Place = { at: number; length: number };
const wrong = ({ at, length }: Place, message: string, hint?: string): never => {
  throw new Wrong({ at, length: Math.max(1, length), message, hint });
};

/* ---------- its words ---------- */

type Kind = 'name' | 'keyword' | 'int' | 'float' | 'text' | 'sign' | 'line' | 'in' | 'out' | 'end';
type Token = Place & { kind: Kind; text: string; parts?: (string | Token[])[] };

export const KEYWORDS = 'fn let return if then else when match try catch and or not true false null query for in raise use record type'.split(' ');
/** The values Lotaki reads and this example doesn't. */
const LATER = ['match', 'try', 'raise', 'for', 'query'];
/** Behind what this example can't do. */
export const LATER_ON = "It's part of DTL, so Lotaki will.";
/** What stands between two values, so a line can't start with it. */
const BETWEEN = '| ?? or || and && == != < <= > >= in + - ++ * / %'.split(' ');
const SIGNS = '... => -> == != <= >= ++ && || ?? ?. .. :: + - * / % < > = : ! | ? . , ( ) [ ] { }'.split(' ');
const WORD = /[$\p{L}_][\p{L}\p{N}_]*/uy;
const NUMBER = /\d+(?:\.\d+)?(?:[eE][+-]?\d+)?/y;
const LARGEST = 9223372036854775807n;
const ESCAPED: Record<string, string> = { n: '\n', t: '\t', r: '\r', '\\': '\\', '"': '"', '{': '{' };
/** How deep one thing can be in another. */
const DEEPEST = 256;
const DEEPEST_TEXT = 64;

export function tokensOf(text: string): Token[] {
  let i = 0;
  const reads = (what: RegExp) => {
    what.lastIndex = i;
    return what.exec(text)?.[0] ?? '';
  };
  const here = (length = 1) => ({ at: i, length });
  /** After `{-`. These can be in each other. */
  const comment = () => {
    const start = i;
    let open = 0;
    do {
      if (text.startsWith('{-', i)) open++;
      else if (text.startsWith('-}', i)) open--;
      else {
        if (++i > text.length) wrong({ at: start, length: 2 }, 'This comment has no -} at its end.');
        continue;
      }
      i += 2;
    } while (open);
  };
  const textAt = (depth: number): Token => {
    const at = i++;
    const parts: Token['parts'] = [''];
    const add = (more: string) => {
      const last = parts.length - 1;
      if (typeof parts[last] === 'string') parts[last] += more;
      else parts.push(more);
    };
    if (depth > DEEPEST_TEXT) wrong({ at, length: 1 }, 'These texts are too deep in each other.', 'It ends at 64 levels.');
    for (;;) {
      const c = text[i];
      if (c === undefined || c === '\n' || c === '\r')
        wrong({ at, length: i - at }, 'This text has no quote at its end.', 'A text stays on one line. Write \\n for a new line in it.');
      if (c === '"') return { kind: 'text', at, length: ++i - at, text: text.slice(at, i), parts };
      if (c === '\\') {
        const next = text[i + 1];
        add(ESCAPED[next] ?? c);
        i += next in ESCAPED ? 2 : 1;
        continue;
      }
      // a regular expression keeps {4} and {2,5}
      const count = c === '{' && reads(/\{\d+(?:,\d*)?\}/y);
      if (c !== '{' || count) {
        add(count || c);
        i += (count || c).length;
        continue;
      }
      const open = here();
      i++;
      const inside = tokens(depth);
      if (inside.length < 2) wrong(open, "There's nothing between these brackets.", 'For a bracket in a text, write \\{.');
      parts.push(inside);
    }
  };
  /** Up to the end, or in a text up to the bracket that closes it. */
  const tokens = (depth: number): Token[] => {
    const found: Token[] = [];
    const levels = [0];
    let open = 0;
    let fresh = !depth;
    const put = (kind: Kind, length: number) => {
      found.push({ kind, at: i, length, text: text.slice(i, i + length) });
      i += length;
    };
    for (;;) {
      if (fresh) {
        const space = reads(/[ \t]*/y);
        i += space.length;
        // a line with nothing on it says nothing about the level
        fresh = false;
        if (!/^(?:[\r\n]|--|$)/.test(text.slice(i, i + 2))) {
          const wide = space.replaceAll('\t', '    ').length;
          if (wide > levels.at(-1)!) {
            if (!found.length) wrong(here(), 'The first line starts at the very left.');
            levels.push(wide);
            put('in', 0);
          }
          while (wide < levels.at(-1)!) {
            levels.pop();
            put('out', 0);
          }
          if (wide !== levels.at(-1)) wrong(here(), "This line isn't in line with any of the ones above.");
        }
      }
      const c = text[i] && String.fromCodePoint(text.codePointAt(i)!);
      if (c === undefined) {
        if (depth) wrong({ at: i, length: 1 }, 'This text has no quote at its end.');
        for (const _ of levels.slice(1)) put('out', 0);
        put('end', 0);
        return found;
      }
      if (c === '\n' || c === '\r') {
        if (depth) wrong(here(), 'This text has no quote at its end.', 'A text stays on one line.');
        const { length } = reads(/\r\n|[\r\n]/y);
        if (found.length && !['line', 'out'].includes(found.at(-1)!.kind)) put('line', length);
        else i += length;
        fresh = true;
      } else if (c === ' ' || c === '\t') i++;
      else if (text.startsWith('--', i)) i += reads(/[^\r\n]*/y).length;
      else if (text.startsWith('{-', i)) comment();
      else if (c === '"') found.push(textAt(depth + 1));
      else if (/\d/.test(c)) {
        const number = reads(NUMBER);
        const whole = /^\d+$/.test(number);
        if (whole ? BigInt(number) > LARGEST : !Number.isFinite(Number(number)))
          wrong(here(number.length), 'This number is too large.');
        put(whole ? 'int' : 'float', number.length);
      } else {
        const word = reads(WORD);
        const sign = word ? '' : SIGNS.find((s) => text.startsWith(s, i));
        if (!word && !sign) {
          const say = { "'": 'A text goes in double quotes.', '&': "It's and, or &&." }[c];
          wrong(here(c.length), say ?? `DTL has no ${c} here.`);
        }
        if (word === '$') wrong(here(), 'A name goes behind the $.');
        if (depth && sign === '{') open++;
        if (depth && sign === '}' && !open--) {
          put('end', 1);
          return found;
        }
        put(sign ? 'sign' : KEYWORDS.includes(word) ? 'keyword' : 'name', (word || sign!).length);
      }
    }
  };
  return tokens(0);
}

/* ---------- what they say ---------- */

export type Plain = null | boolean | bigint | number;
export type Node = Place & {
  /** It has something piped into it: where it starts and ends itself, what comes before it, and where that is. */
  pipe?: Place & { after: Node; before: Place };
} & (
    | { kind: 'value'; value: Plain }
    | { kind: 'text'; parts: (string | Node)[] }
    | { kind: 'name'; name: string }
    | { kind: 'call'; name: string; args: Node[] }
    /** What comes out of a pipe goes into something you worked out. */
    | { kind: 'into'; value: Node; fn: Node }
    | { kind: 'list'; items: Node[] }
    | { kind: 'object'; entries: [string, Node][] }
    | { kind: 'if'; test: Node; yes: Node; no?: Node }
    | { kind: 'lambda'; takes: string[]; gives: Node }
    | { kind: 'not'; of: Node }
    | { kind: 'minus'; of: Node }
    | { kind: 'two'; op: string; left: Node; right: Node }
    | { kind: 'field'; of: Node; name: string; maybe: boolean }
    | { kind: 'index'; of: Node; index: Node; maybe: boolean }
    /** `let y = 2 in y * 3` */
    | { kind: 'let'; name: string; value: Node; then: Node }
  );
/** `whole` is where the value starts and ends. */
export type Line = { name?: Place & { word: string }; value: Node; whole: Place; ends: boolean };
export type Param = Place & { name: string; type: string; start?: Node };
export type Fn = {
  name: string;
  /** Where its name is. */
  place: Place;
  params: Param[];
  gives: string;
  lines: Line[];
};

const COMPARED = ['==', '!=', '<', '<=', '>', '>=', 'in'];
const SAME: Record<string, string> = { '&&': 'and', '||': 'or' };
/** The name of what `filter(> 1)` leaves out. Nobody can type it. */
const LEFT = ' it';

/** Reads it. It throws a Wrong at the first thing that isn't right. */
export function reader(text: string) {
  let i = 0;
  let deep = 0;
  /** In what a let gives, `in` ends it. Brackets take that away again. */
  let ends = false;
  const reading = <T>(isLet: boolean, read: () => T): T => {
    const was = ends;
    ends = isLet;
    const found = read();
    ends = was;
    return found;
  };
  /** What's between brackets in a text is read on its own. */
  let tokens = tokensOf(text);
  const now = (more = 0) => tokens[Math.min(i + more, tokens.length - 1)];
  const next = () => tokens[i++];
  /** A sign or a keyword. A text that says the same isn't one. */
  const is = (words: string | string[], more = 0) => {
    const { kind, text } = now(more);
    return (kind === 'sign' || kind === 'keyword') && (Array.isArray(words) ? words.includes(text) : words === text);
  };
  const eat = (word: string) => is(word) && !!next();
  const fail = (message: string, hint?: string, at: Place = now()) => wrong(at, message, hint);
  const need = (word: string, message: string, hint?: string) => {
    if (!eat(word)) fail(message, hint);
  };
  const closed = (word: string) => need(word, `There's a ${word} missing here.`);
  const goesOn = (at?: Place) => fail("This goes on from the line above, so it can't be further in.", 'Put it right under that line.', at);
  /** Line breaks, and in brackets also lines that are further in or out. */
  const lines = () => {
    if (now().kind === 'line') i++;
    if (now().kind === 'in') goesOn();
  };
  const free = () => {
    while (['line', 'in', 'out'].includes(now().kind)) i++;
  };
  const later = (at: Token) => {
    throw new Wrong({
      ...at,
      message: `This example can't run ${at.text}.`,
      hint: LATER_ON,
      later: true,
    });
  };
  const from = (start: Place): Place => {
    const last = tokens[i - 1];
    return { at: start.at, length: last.at + last.length - start.at };
  };
  /** Counts how deep you are while it reads something. */
  const deeper = <T>(read: () => T): T => {
    if (++deep > DEEPEST) fail('This is too deep in itself.', `It ends at ${DEEPEST} levels.`);
    const found = read();
    deep--;
    return found;
  };
  /** Things with commas between them, up to `end`. */
  const several = <T>(end: string, read: () => T, last = true): T[] => {
    const found: T[] = [];
    free();
    while (!is(end)) {
      found.push(reading(false, read));
      free();
      if (!eat(',')) break;
      free();
      if (is(end) && !last) fail('Nothing comes after this comma.', 'Take it out.', tokens[i - 1]);
    }
    closed(end);
    return found;
  };

  const name = (message: string) => {
    if (now().kind !== 'name') fail(message, now().kind === 'keyword' ? `DTL uses ${now().text} itself.` : undefined);
    return next();
  };
  /** A name with others in front of it, such as json::parse. */
  const fullName = () => {
    const first = next();
    if (is(':') && now(1).kind === 'name' && is('::', 2)) later({ ...now(1), text: 'the functions of a team' });
    let full = first.text;
    while (eat('::')) full += `::${(is('query') ? next() : name('The name of a function goes here.')).text}`;
    return { full, place: from(first) };
  };

  const expression = (): Node => {
    const start = now();
    let value = either();
    for (let n = 1; is('|'); n++) {
      const before = from(start);
      inRow(n);
      lines();
      const step = now();
      const after = value;
      if (now().kind !== 'name') {
        const fn = either();
        value = { kind: 'into', value, fn, ...from(start), pipe: { ...from(step), after, before } };
        continue;
      }
      const { full, place } = fullName();
      const args = eat('(') ? several(')', argument, false) : [];
      value = { kind: 'call', name: full, args: [value, ...args], ...place, pipe: { ...from(step), after, before } };
      if (is('=>')) fail('After a pipe, a name is a function.', 'Put the lambda in brackets: | (x => x + 1)');
    }
    return value;
  };
  const inRow = (n: number) => (n < DEEPEST ? next() : fail('These are too many in a row.', `It ends at ${DEEPEST}.`));
  /** Any number of these with `op` between them, from the left. */
  const joined = (op: string, read: () => Node) => (): Node => {
    const start = now();
    let left = read();
    for (let n = 1; is(op) || (now().kind === 'sign' && SAME[now().text] === op); n++) {
      inRow(n);
      lines();
      left = { kind: 'two', op, left, right: read(), ...from(start) };
    }
    return left;
  };
  const not = (): Node => {
    const start = now();
    if (!eat('not') && !eat('!')) return compared();
    return { kind: 'not', of: deeper(not), ...from(start) };
  };
  const compared = (): Node => {
    const start = now();
    const left = sum();
    if (!is(COMPARED) || (ends && is('in'))) return left;
    const op = next().text;
    lines();
    if (is('not')) fail("not can't go here.", 'Use ! or brackets.');
    const right = sum();
    if (is(COMPARED) && !(ends && is('in'))) fail("One comparison can't go on in another.", 'Put and between them.');
    return { kind: 'two', op, left, right, ...from(start) };
  };
  const run = (ops: string[], read: () => Node) => (): Node => {
    const start = now();
    let left = read();
    for (let n = 1; is(ops); n++) {
      const op = inRow(n).text;
      lines();
      left = { kind: 'two', op, left, right: read(), ...from(start) };
    }
    return left;
  };
  const unary = (): Node =>
    deeper(() => {
      const start = now();
      if (eat('-')) return { kind: 'minus', of: unary(), ...from(start) };
      if (eat('!')) return { kind: 'not', of: unary(), ...from(start) };
      return after(value(), start);
    });
  const sum = run(['+', '-', '++'], run(['*', '/', '%'], unary));
  const either = joined('??', joined('or', joined('and', not)));
  /** The fields and indexes after a value. */
  const after = (of: Node, start: Place): Node => {
    let maybe = false;
    for (let n = 1; ; n++) {
      if (is('?.')) maybe = true;
      if (n >= DEEPEST && is(['.', '?.', '['])) inRow(n);
      if (eat('.') || (is('?.') && !is('[', 1) && eat('?.'))) {
        const field = is('type') ? next() : name('The name of a field goes here.');
        of = { kind: 'field', of, name: field.text, maybe, ...from(start) };
      } else if (eat('[') || (is('?.') && next() && next())) {
        const index = reading(false, expression);
        closed(']');
        of = { kind: 'index', of, index, maybe, ...from(start) };
      } else return of;
    }
  };

  /** Whether a lambda starts here, with its names in brackets. */
  const isLambda = () => {
    let n = 1;
    while (now(n).kind === 'name' && is(',', n + 1)) n += 2;
    if (now(n).kind === 'name') n++;
    return is(')', n) && is('=>', n + 1);
  };
  const lambda = (): Node => {
    const start = now();
    const takes = eat('(') ? several(')', () => next().text) : [next().text];
    need('=>', 'The arrow of the lambda goes here.');
    free();
    return { kind: 'lambda', takes, gives: expression(), ...from(start) };
  };
  const argument = (): Node => {
    const start = now();
    if (!is(COMPARED.slice(0, -1))) return expression();
    const op = next().text;
    free();
    const right = expression();
    const place = from(start);
    return { kind: 'lambda', takes: [LEFT], gives: { kind: 'two', op, left: { kind: 'name', name: LEFT, ...place }, right, ...place }, ...place };
  };
  const value = (): Node => {
    const start = now();
    const { kind, text, parts } = start;
    if (kind === 'keyword' && LATER.includes(text)) later(start);
    if (kind === 'name') {
      if (is('=>', 1)) return lambda();
      const { full, place } = fullName();
      if (eat('(')) return { kind: 'call', name: full, args: several(')', argument, false), ...place };
      return { kind: 'name', name: full, ...place };
    }
    if (kind === 'int' || kind === 'float') {
      next();
      return { ...start, kind: 'value', value: kind === 'int' ? BigInt(text) : Number(text) };
    }
    if (kind === 'text') {
      next();
      return { at: start.at, length: start.length, kind, parts: parts!.map((p) => (typeof p === 'string' ? p : inside(p))) };
    }
    if (eat('true') || eat('false')) return { ...start, kind: 'value', value: text === 'true' };
    if (eat('null')) return { ...start, kind: 'value', value: null };
    if (is('(')) {
      if (isLambda()) return lambda();
      next();
      if (eat(')')) return { kind: 'value', value: null, ...from(start) };
      const found = reading(false, expression);
      if (is(',')) fail("There's one value in brackets.", 'For a lambda with two names, write (x, y) => …');
      closed(')');
      return found;
    }
    if (eat('[')) return { kind: 'list', items: several(']', () => (is('...') ? later({ ...now(), text: '... in a list' }) : expression())), ...from(start) };
    if (eat('{')) return { kind: 'object', entries: several('}', entry), ...from(start) };
    if (eat('if')) {
      lines();
      const test = expression();
      lines();
      need('then', 'After the condition comes then.');
      lines();
      const yes = expression();
      // the else can be on a line of its own, and without one the next line can still go on from all of it
      if (now().kind === 'line' && is(['else', ...BETWEEN], 1)) next();
      if (!eat('else')) return { kind: 'if', test, yes, ...from(start) };
      lines();
      return { kind: 'if', test, yes, no: expression(), ...from(start) };
    }
    if (is('fn')) later({ ...start, text: 'a lambda that starts with fn' });
    if (is('let')) {
      const { name, value } = line();
      return name ? fail("After a let in a value comes in, and what it's for.", 'Such as: let y = 2 in y * 3') : value;
    }
    if (is('return')) fail('return starts a line of its own.');
    if (is(BETWEEN) && tokens[i - 1]?.kind === 'line') starts();
    if (['end', 'line', 'out', 'in'].includes(kind)) fail('A value goes here.');
    return fail(`A value goes here, and not ${text}.`);
  };
  const entry = (): [string, Node] => {
    if (is('...')) later({ ...now(), text: '... in an object' });
    const key = now();
    const [word] = key.parts ?? [key.text];
    if (!['name', 'keyword', 'text'].includes(key.kind) || (key.parts && (key.parts.length > 1 || typeof word !== 'string')))
      fail('The name of an entry goes here.', 'Such as {topic: "refund"}.');
    next();
    if (eat(':')) {
      free();
      return [word as string, expression()];
    }
    if (key.kind !== 'name') fail('A : goes here, and then the value.');
    return [key.text, { ...key, kind: 'name', name: key.text }];
  };
  const inside = (part: Token[]): Node => {
    const [was, at] = [tokens, i];
    [tokens, i] = [part, 0];
    const found = reading(false, expression);
    left("There's more here than one value.");
    [tokens, i] = [was, at];
    return found;
  };
  const starts = () => fail("A line can't start with a sign.", 'Put it at the end of the line above.');
  /** Whatever comes after something that's complete. */
  const left = (message: string) => {
    const { kind, text } = now();
    if (kind === 'end') return;
    if (kind === 'name' && ['and', 'or', 'not', 'in'].includes(text.toLowerCase()))
      fail(`${text} is a name here.`, "DTL's own words are in lower case.");
    if (is('not') || is('!')) fail('DTL has no not in.', 'Write not (a in b).');
    if (is('=')) fail('To compare you write two of them: ==.');
    if (kind === 'name' && text === 'is') fail('DTL has no is.', 'Write == null.');
    if (is(BETWEEN) && tokens[i - 1]?.kind === 'line') starts();
    fail(message);
  };

  /** A value, and where it starts and ends. */
  const whole = (read = expression) => {
    const start = now();
    const value = read();
    return { value, whole: from(start) };
  };
  const line = (): Line => {
    if (is('use')) later(now());
    if (eat('return')) return { ...whole(), ends: true };
    if (!is('let')) return { ...whole(), ends: false };
    const start = next();
    const { text: word, at, length } = name('A name goes here.');
    need('=', 'A = goes here, and then the value.');
    if (now().kind === 'line') next();
    // only one with an in behind it can be further in
    const further = now().kind === 'in' && next();
    const found = whole(() => reading(true, expression));
    if (now().kind === 'line' && is('in', 1)) next();
    if (eat('in')) {
      free();
      const then = expression();
      const all = from(start);
      return { value: { kind: 'let', name: word, value: found.value, then, ...all }, whole: all, ends: false };
    }
    if (further) goesOn(further);
    return { name: { word, at, length }, ...found, ends: false };
  };
  /** The lines of a function, up to where they stop. */
  const statements = (): Line[] => {
    const found: Line[] = [];
    while (!['end', 'out'].includes(now().kind)) {
      found.push(line());
      // a let can have more behind it
      if (found.at(-1)!.name && is(['let', 'return', 'use'])) continue;
      if (now().kind !== 'line') break;
      next();
    }
    return found;
  };
  const type = () => {
    if (is('record')) later(now());
    const { text } = name('Its type goes here.');
    if (!eat('[')) return text;
    closed(']');
    return `${text}[]`;
  };
  const param = (): Param => {
    if (is('...')) later({ ...now(), text: 'a ... parameter' });
    const named = is('type') ? next() : name('The name of a parameter goes here.');
    need(':', `Say what ${named.text} is, such as ${named.text}: string.`);
    const { text, at, length } = named;
    return { name: text, at, length, type: type(), start: eat('=') ? expression() : undefined };
  };
  const more = () => {
    if (is(['fn', 'type'])) later({ ...now(), text: 'more than one function in a text' });
  };
  const fn = (): Fn => {
    if (is('type')) later({ ...now(), text: 'a type of your own' });
    need('fn', 'A function starts with fn and its name.', 'Such as: fn double(n: int) -> int => n * 2');
    const place = name('The name of the function goes here.');
    if (is('::')) fail("This name can't have :: in it.");
    need('(', 'What it takes goes in brackets behind its name.', "Without anything it's ().");
    const params = several(')', param);
    need('->', 'Say what comes out of it, such as -> int.');
    const gives = type();
    if (now().kind === 'line') next();
    const short = is('=>');
    if (!short && !is(':')) fail('After the type comes a :, and then what it does.');
    next();
    // with only empty lines behind it, it does nothing
    if (now().kind === 'line' && now(1).kind === 'end') next();
    if (now().kind === 'line' && now(1).kind === 'in') i += 2;
    else if (short) {
      lines();
      const found = whole();
      free();
      more();
      left("There's more here than one value.");
      return { name: place.text, place, params, gives, lines: [{ ...found, ends: false }] };
    }
    const all = statements();
    // the first step back to the left ends it
    const ended = now().kind === 'out';
    free();
    more();
    if (ended && now().kind !== 'end')
      fail('The function ended before this line.', 'A bracket over several lines closes on a line of its own, right under the line that opened it.');
    left("There's more on this line than one value.");
    return { name: place.text, place, params, gives, lines: all };
  };
  return {
    fn,
    call: () => {
      if (now().kind === 'end') fail('Write a call, and its answer shows up here.');
      const found = expression();
      free();
      left("There's more here than one value.");
      return found;
    },
    /** One value in a call, and where it starts and ends. */
    argument: () => {
      const { whole: place } = whole(argument);
      free();
      left("There's more here than one value.");
      return place;
    },
  };
}
