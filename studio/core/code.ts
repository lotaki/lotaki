/** The languages Studio shows. `rules` are access rules: words of their own around conditions in DTL. */
export type Language = 'rust' | 'dql' | 'dtl' | 'rules';
/** What a piece is: a comment, a text, a type or a parameter, or a word of the language. */
export type Look = 'no' | 'va' | 'pa' | 'wo';
export type Piece = { text: string; look?: Look };

const words = (all: string) => all.trim().replace(/\s+/g, '|');
/** One of these, and not a field or a part of a longer name. */
const oneOf = (all: string) => String.raw`(?<![\w.$])(?:${words(all)})(?!\w)`;

/** `\"` doesn't end a text, and one that's still open ends with its line. */
const TEXT = String.raw`"(?:\\.|[^"\\\n])*"?`;
/** A text in DTL can have values in it, between { and }, and those can have a text too. */
const FILLED = String.raw`"(?:\\.|\{(?:"[^"\n]*"|[^"{}\n])*\}|[^"\\\n])*"?`;
const DASHES = String.raw`--[^\n]*`;

const DTL: [Look, string][] = [
  // a long comment can have another one in it
  ['no', String.raw`${DASHES}|\{-(?:\{-[^]*?-\}|[^])*?(?:-\}|$)`],
  ['va', FILLED],
  ['pa', String.raw`\$\w+|(?<=(?::|->)\s*)(?:bool|int|float|number|string|array|object|datetime|any)\b(?:\[\])?`],
  // with a value after its colon it's a key, whatever the name is. After else and try a block can start
  [
    'wo',
    String.raw`${oneOf('else')}|${oneOf(`fn let return if then when match try catch and or not true false null
      query for in raise use record type`)}(?!\s*:[^\S\n]*[^\s])`,
  ],
];

/** What's between backticks in a query. */
const DTL_IN_IT = 'dtl';

const LANGUAGES: Record<Language, [Look | typeof DTL_IN_IT, string][]> = {
  dtl: DTL,
  rules: [
    ['no', String.raw`\/\/[^\n]*`],
    ...DTL,
    ['wo', String.raw`(?<=(?:^|\n)\s*)(?:allow|require|limit)\b|${oneOf('within except has where')}`],
  ],
  rust: [
    ['no', String.raw`\/\/[^\n]*|\/\*[^]*?(?:\*\/|$)`],
    // a text can go on on the next line, and a single character has quotes too
    ['va', String.raw`r#"[^]*?(?:"#|$)|"(?:\\[^]|[^"\\])*"?|'(?:\\[^'\n]+|[^'\\\n])'`],
    ['wo', String.raw`#!?\[[^\]\n]*\]?`],
    ['pa', String.raw`\b[A-Z]\w*|${oneOf('bool char str u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128 isize f32 f64')}`],
    [
      'wo',
      String.raw`(?<!\w)(?:${words(`as async await break const continue crate dyn else enum extern false fn for if impl
        in let loop match mod move mut pub ref return self static struct super trait true type unsafe use where
        while`)})\b`,
    ],
  ],
  dql: [
    ['no', DASHES],
    ['va', TEXT],
    [DTL_IN_IT, '`[^`]*`?'],
    ['pa', String.raw`\$\w*`],
    // the first word of a step, so a column can have the same name
    [
      'wo',
      String.raw`(?<=(?:^|[|(\n])\s*)(?:${words(`source insert upsert update delete param given option where filter
        select rename drop compute sheet transform cast dropNulls fillNulls flatten unnestObject nest pivot unpivot
        distinct dedupe sample assert timeBucket gapfill sort limit skip topPerGroup groupBy aggregate histogram
        window lookup join asofJoin crossJoin intersect except merge branch tap callFunction callApp algo asOf
        match near walk with set rows returning`)})\b`,
    ],
    [
      'wo',
      oneOf(`and or not in not_in is is_null is_not_null null true false between like not_like ilike not_ilike
        contains icontains starts_with ends_with istarts_with iends_with asc desc nulls as by on for`),
    ],
  ],
};

const SPLIT = new Map(
  Object.entries(LANGUAGES).map(([language, parts]) => [
    language,
    // what splits a text is in the answer as well, with a place for each part of the expression
    { looks: [undefined, ...parts.map(([look]) => look)], by: new RegExp(parts.map(([, part]) => `(${part})`).join('|')) },
  ]),
);

/** Code in pieces, each with what it is. Together they're the same text again, also while you're still typing it. */
export function coloured(text: string, language: Language): Piece[] {
  const { looks, by } = SPLIT.get(language)!;
  return text.split(by).flatMap((part, i) => {
    if (!part) return [];
    const look = looks[i % looks.length];
    return look === DTL_IN_IT ? coloured(part, 'dtl') : [{ text: part, look }];
  });
}
